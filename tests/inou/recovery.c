// SPDX-License-Identifier: GPL-2.0-only
// VM-only fake controller. No ACPI, MMIO or physical hardware access.
#include <linux/miscdevice.h>
#include <linux/module.h>
#include <linux/suspend.h>
#include "fan_guard.h"

static struct fan_guard guard;
static atomic_t opened = ATOMIC_INIT(0);
static int fault;
module_param(fault, int, 0600);

/* Deliberately keep unrelated bits set in both simulated registers. */
static u8 regs[] = { 0x03, 0x20 };
static const u8 masks[] = { BIT(2), BIT(7) };
static bool bad_order;

static int fake_read(void *ctx, enum fan_flag flag)
{
	if (READ_ONCE(fault) == 1)
		return -ENODEV;
	return !!(regs[flag] & masks[flag]);
}

static int fake_set(void *ctx, enum fan_flag flag, bool on)
{
	int error = READ_ONCE(fault);

	if (error == 1)
		return -ENODEV;
	if (flag == FAN_SPLIT && (regs[FAN_ENABLE] & masks[FAN_ENABLE]))
		bad_order = true;
	if (flag == FAN_ENABLE && on && !(regs[FAN_SPLIT] & masks[FAN_SPLIT]))
		bad_order = true;
	if (flag == FAN_ENABLE && !on && error == 2)
		return 0; /* acknowledged but ignored */
	if (flag == FAN_ENABLE && on && error == 3)
		return -EIO; /* partial activation */
	if (on)
		regs[flag] |= masks[flag];
	else
		regs[flag] &= ~masks[flag];
	return 0;
}

static const struct fan_ops fake_ops = { .read = fake_read, .set = fake_set };

static int lease_open(struct inode *inode, struct file *file)
{
	int ret;

	if (atomic_cmpxchg(&opened, 0, 1))
		return -EBUSY;
	ret = fan_begin(&guard);
	if (ret)
		atomic_set(&opened, 0);
	return ret;
}

static int lease_close(struct inode *inode, struct file *file)
{
	int ret = fan_stop(&guard, false);

	atomic_set(&opened, 0);
	return ret;
}

static ssize_t lease_ping(struct file *file, const char __user *buf, size_t n, loff_t *pos)
{
	int ret = fan_heartbeat(&guard);

	return ret ? ret : n;
}

static const struct file_operations lease_ops = {
	.owner = THIS_MODULE,
	.open = lease_open,
	.release = lease_close,
	.write = lease_ping,
};

static ssize_t status_show(struct device *dev, struct device_attribute *attr, char *buf)
{
	static const char * const states[] = { "idle", "active", "pending" };
	ssize_t n;

	mutex_lock(&guard.lock);
	n = sysfs_emit(buf, "%s %02x %02x %s\n", states[guard.state],
		       regs[0], regs[1], bad_order ? "invalid" : "ok");
	mutex_unlock(&guard.lock);
	return n;
}
static DEVICE_ATTR_RO(status);
static struct attribute *lease_attrs[] = { &dev_attr_status.attr, NULL };
ATTRIBUTE_GROUPS(lease);
static struct miscdevice lease = {
	.minor = MISC_DYNAMIC_MINOR,
	.name = "inou-test",
	.fops = &lease_ops,
	.groups = lease_groups,
	.mode = 0600,
};

static int sleep_event(struct notifier_block *nb, unsigned long event, void *data)
{
	switch (event) {
	case PM_SUSPEND_PREPARE:
	case PM_HIBERNATION_PREPARE:
		return notifier_from_errno(fan_stop(&guard, true));
	case PM_POST_SUSPEND:
	case PM_POST_HIBERNATION:
		fan_resume(&guard);
		break;
	}
	return NOTIFY_OK;
}
static struct notifier_block pm = { .notifier_call = sleep_event };

static int __init test_init(void)
{
	int ret;

	fan_guard_init(&guard, &fake_ops, NULL, 1000);
	ret = register_pm_notifier(&pm);
	if (ret)
		return ret;
	ret = misc_register(&lease);
	if (ret)
		unregister_pm_notifier(&pm);
	return ret;
}

static void __exit test_exit(void)
{
	misc_deregister(&lease);
	unregister_pm_notifier(&pm);
	cancel_delayed_work_sync(&guard.watchdog);
}
module_init(test_init);
module_exit(test_exit);
MODULE_LICENSE("GPL");
MODULE_DESCRIPTION("In-memory INOU recovery test fixture");
