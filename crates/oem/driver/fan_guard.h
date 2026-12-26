/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef MCD_FAN_GUARD_H
#define MCD_FAN_GUARD_H

#include <linux/jiffies.h>
#include <linux/delay.h>
#include <linux/module.h>
#include <linux/mutex.h>
#include <linux/workqueue.h>

/* Transport owns the controller and changes only the requested bit under its
 * own lock. It must outlive pending recovery, including after file close.
 */
enum fan_flag { FAN_ENABLE, FAN_SPLIT };
enum fan_state { FAN_IDLE, FAN_ACTIVE, FAN_RECOVERING, FAN_KEYS, FAN_BOOST };

struct fan_ops {
	int (*read)(void *ctx, enum fan_flag flag);
	int (*set)(void *ctx, enum fan_flag flag, bool on);
	int (*release_mode)(void *ctx);
};

struct fan_guard {
	struct mutex lock;
	struct delayed_work watchdog;
	const struct fan_ops *ops;
	void *ctx;
	enum fan_state state;
	unsigned long deadline;
	unsigned long timeout;
	bool suspended;
};

static int fan_check(struct fan_guard *g, enum fan_flag flag, bool on)
{
	int v = g->ops->read(g->ctx, flag);

	return v < 0 ? v : v == on ? 0 : -EIO;
}

static int fan_change(struct fan_guard *g, enum fan_flag flag, bool on)
{
	int ret = g->ops->set(g->ctx, flag, on);

	return ret ?: fan_check(g, flag, on);
}

/* TUXEDO uw_set_fan_auto: disable the tables before removing the split.
 * Never touch the split if disabling the tables cannot be confirmed.
 */
static int fan_restore_locked(struct fan_guard *g)
{
	int ret, v;
	enum fan_flag flag;

	lockdep_assert_held(&g->lock);
	if (g->state == FAN_IDLE)
		return 0;
	if (g->state == FAN_KEYS || g->state == FAN_BOOST) {
		ret = g->ops->release_mode(g->ctx);
		if (ret)
			goto retry;
		goto released;
	}
	g->state = FAN_RECOVERING;
	for (flag = FAN_ENABLE; flag <= FAN_SPLIT; flag++) {
		v = g->ops->read(g->ctx, flag);
		if (v < 0 || v > 1) {
			ret = v < 0 ? v : -EIO;
			goto retry;
		}
		if (v) {
			ret = fan_change(g, flag, false);
			if (ret)
				goto retry;
		}
	}
	ret = fan_check(g, FAN_ENABLE, false);
	if (!ret && g->ops->release_mode)
		ret = g->ops->release_mode(g->ctx);
	if (ret)
		goto retry;
released:
	g->state = FAN_IDLE;
	cancel_delayed_work(&g->watchdog);
	module_put(THIS_MODULE);
	return 0;
retry:
	mod_delayed_work(system_wq, &g->watchdog, msecs_to_jiffies(250));
	return ret;
}

static void fan_watchdog(struct work_struct *work)
{
	struct fan_guard *g = container_of(to_delayed_work(work), struct fan_guard, watchdog);
	unsigned long now;

	mutex_lock(&g->lock);
	now = jiffies;
	if ((g->state == FAN_ACTIVE || g->state == FAN_KEYS || g->state == FAN_BOOST) &&
	    time_before(now, g->deadline))
		mod_delayed_work(system_wq, &g->watchdog, g->deadline - now);
	else
		fan_restore_locked(g);
	mutex_unlock(&g->lock);
}

static void fan_guard_init(struct fan_guard *g, const struct fan_ops *ops,
			   void *ctx, unsigned int timeout_ms)
{
	mutex_init(&g->lock);
	INIT_DELAYED_WORK(&g->watchdog, fan_watchdog);
	g->ops = ops;
	g->ctx = ctx;
	g->state = FAN_IDLE;
	g->suspended = false;
	g->timeout = msecs_to_jiffies(timeout_ms);
}

/* Called only after both tables have been staged and verified separately. */
static int fan_begin(struct fan_guard *g)
{
	int ret = -EBUSY;

	mutex_lock(&g->lock);
	if (g->suspended || g->state != FAN_IDLE)
		goto out;
	/* A pre-existing custom or split state does not belong to us. */
	ret = fan_check(g, FAN_ENABLE, false) ?: fan_check(g, FAN_SPLIT, false);
	if (ret)
		goto out;
	/* A file reference alone disappears when the owner dies. Keep the
	 * recovery worker available until both controls read back as off.
	 */
	if (!try_module_get(THIS_MODULE)) {
		ret = -ENODEV;
		goto out;
	}
	g->state = FAN_RECOVERING;
	ret = fan_change(g, FAN_SPLIT, true);
	if (!ret) {
		/* The EC needs the split established before tables are enabled. */
		msleep(50);
		ret = fan_change(g, FAN_ENABLE, true);
	}
	if (ret) {
		fan_restore_locked(g);
		goto out;
	}
	g->state = FAN_ACTIVE;
	g->deadline = jiffies + g->timeout;
	mod_delayed_work(system_wq, &g->watchdog, g->timeout);
out:
	mutex_unlock(&g->lock);
	return ret;
}

static int fan_heartbeat(struct fan_guard *g)
{
	int ret = -ESTALE;

	mutex_lock(&g->lock);
	if (g->state == FAN_ACTIVE) {
		ret = fan_check(g, FAN_ENABLE, true) ?: fan_check(g, FAN_SPLIT, true);
		if (!ret && time_after_eq(jiffies, g->deadline))
			ret = -ETIMEDOUT;
		if (ret)
			fan_restore_locked(g);
		else
			g->deadline = jiffies + g->timeout;
	}
	mutex_unlock(&g->lock);
	return ret;
}

static int fan_stop(struct fan_guard *g, bool preparing_sleep)
{
	int ret;

	mutex_lock(&g->lock);
	ret = fan_restore_locked(g);
	if (preparing_sleep && !ret)
		g->suspended = true;
	mutex_unlock(&g->lock);
	/* If a watchdog invocation was already running when we restored,
	 * wait for it before the caller drops its module/file reference.
	 */
	if (!ret)
		cancel_delayed_work_sync(&g->watchdog);
	return ret;
}

static void fan_resume(struct fan_guard *g)
{
	mutex_lock(&g->lock);
	g->suspended = false;
	mutex_unlock(&g->lock);
}
#endif
