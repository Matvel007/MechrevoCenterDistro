// SPDX-License-Identifier: GPL-2.0-only
// INOU transport. Read-only by default; guarded writers are opt-in.
#include <linux/acpi.h>
#include <linux/delay.h>
#include <linux/fs.h>
#include <linux/hex.h>
#include <linux/hwmon.h>
#include <linux/ioport.h>
#include <linux/kstrtox.h>
#include <linux/miscdevice.h>
#include <linux/module.h>
#include <linux/platform_device.h>
#include <linux/power_supply.h>
#include <linux/slab.h>
#include <linux/suspend.h>
#include <linux/sysfs.h>
#include <linux/uaccess.h>
#include <linux/wmi.h>

#include <acpi/battery.h>

#include "fan_guard.h"

/* INOU offsets and inter-command delay: Linux uniwill-acpi.c.
 * The OEM service checks the AML layout before consuming these bytes.
 */
enum {
	GPU_TEMP = 0x44f,
	MAIN_HI = 0x464,
	MAIN_LO = 0x465,
	SECOND_LO_ALT = 0x46b,
	SECOND_HI = 0x46c,
	SECOND_LO = 0x46d,
	BIOS_CTRL = 0x706,
	HANDSHAKE_708 = 0x708,
	HANDSHAKE_709 = 0x709,
	POWER_726 = 0x726,
	CUSTOM_727 = 0x727,
	AP_OEM = 0x741,
	CHARGE_GATE = 0x742,
	FEATURE_748 = 0x748,
	MODE = 0x751,
	PWM1 = 0x75b,
	PWM2 = 0x75c,
	CHARGE_ROMID = 0x770,
	FAN_VERSION = 0x782,
	FAN_CTRL = 0x78e,
	CHARGE_LIMIT = 0x7b9,
	CHARGE_STATE = 0x7c3,
	SPLIT = 0x7c5,
	ENABLE = 0x7c6,
	FAN_CURVE_7C7 = 0x7c7,
};

#define FAN_TABLE_SIZE 0x60
#define FAN_TIMEOUT_MS 5000
#define CHARGE_GATE_ON BIT(2)
#define CHARGE_LIMIT_MASK 0x7f
#define CHARGE_REACHED BIT(7)
#define CHARGE_STATE_ON 0x04
#define CHARGE_STATE_ORIG 0x07
#define CHARGE_ROMID_ORIG 0xff

struct inou_battery {
	struct list_head head;
	struct power_supply *battery;
};

struct inou {
	struct mutex lock;
	struct resource *mem;
	struct device *dev;
	struct fan_guard guard;
	struct device_attribute charge_attr;
	struct acpi_battery_hook charge_hook;
	struct mutex charge_batteries_lock;
	struct list_head charge_batteries;
	u8 charge_state_orig;
	u8 charge_limit_orig;
	u8 charge_threshold;
	bool charge_supported;
	bool charge_active;
	u8 staged[FAN_TABLE_SIZE];
	u8 factory[FAN_TABLE_SIZE];
	bool staged_valid;
	bool factory_valid;
	bool activated;
	bool boost_owned;
	unsigned long tach_seen;
	unsigned long win_ready;
	int base_mode;
	int key_sequence;
};

static struct inou *inou_ec;
static atomic_t lease_opened = ATOMIC_INIT(0);
static atomic_t mode_keys = ATOMIC_INIT(0);

static ssize_t mode_keys_show(struct device *dev, struct device_attribute *attr,
			      char *buf)
{
	return sysfs_emit(buf, "%u\n", atomic_read(&mode_keys));
}
static DEVICE_ATTR_ADMIN_RO(mode_keys);

static bool allow_write;
module_param(allow_write, bool, 0600);
MODULE_PARM_DESC(allow_write, "Enable guarded FAN_V3 table writes");
static bool auto_write;
module_param(auto_write, bool, 0400);
MODULE_PARM_DESC(auto_write, "Check FAN_V3 after userspace verifies the AML layout");

static int read_locked(struct device *dev, u16 offset)
{
	struct inou *ec = dev_get_drvdata(dev);
	union acpi_object arg = {
		.integer = { .type = ACPI_TYPE_INTEGER, .value = offset },
	};
	struct acpi_object_list args = { .count = 1, .pointer = &arg };
	unsigned long long value;
	acpi_status status;

	if (offset >= resource_size(ec->mem))
		return -ERANGE;
	lockdep_assert_held(&ec->lock);
	status = acpi_evaluate_integer(ACPI_HANDLE(dev), "ECRR", &args, &value);
	usleep_range(6000, 12000);
	if (ACPI_FAILURE(status) || value > U8_MAX)
		return -EIO;
	return value;
}

static int write_ec_locked(struct device *dev, u16 offset, u8 value)
{
	struct inou *ec = dev_get_drvdata(dev);
	union acpi_object args[2] = {
		{ .integer = { .type = ACPI_TYPE_INTEGER, .value = offset } },
		{ .integer = { .type = ACPI_TYPE_INTEGER, .value = value } },
	};
	struct acpi_object_list list = { .count = ARRAY_SIZE(args), .pointer = args };

	if (offset >= resource_size(ec->mem))
		return -EPERM;
	lockdep_assert_held(&ec->lock);
	if (ACPI_FAILURE(acpi_evaluate_object(ACPI_HANDLE(dev), "ECRW", &list, NULL)))
		return -EIO;
	usleep_range(6000, 12000);
	return 0;
}

static int write_locked(struct device *dev, u16 offset, u8 value)
{
	if (!allow_write)
		return -EPERM;
	return write_ec_locked(dev, offset, value);
}

static ssize_t read_byte(struct device *dev, u16 offset, char *buf)
{
	struct inou *ec = dev_get_drvdata(dev);
	int value;

	mutex_lock(&ec->lock);
	value = read_locked(dev, offset);
	mutex_unlock(&ec->lock);
	if (value < 0)
		return value;
	return sysfs_emit(buf, "%d\n", value);
}

#define INOU_BYTE(name, offset)						\
static ssize_t name##_show(struct device *dev,				\
			   struct device_attribute *attr, char *buf)	\
{									\
	return read_byte(dev, offset, buf);				\
}									\
static DEVICE_ATTR_ADMIN_RO(name)

INOU_BYTE(mode_byte, MODE);
/* OemDisplayModeDxe publishes the POST result here. Never write it. */
static ssize_t mux_status_show(struct device *dev, struct device_attribute *attr,
			       char *buf)
{
	struct inou *ec = dev_get_drvdata(dev);
	int route, project, sku;

	mutex_lock(&ec->lock);
	route = read_locked(dev, 0x72a);
	project = read_locked(dev, 0x740);
	sku = read_locked(dev, 0x7d2);
	mutex_unlock(&ec->lock);
	if (route < 0 || project < 0 || sku < 0)
		return -EIO;
	return sysfs_emit(buf, "%d %d %d\n", route & 3, project, sku & 31);
}
static DEVICE_ATTR_RO(mux_status);

/* ECSpec SupportByteOneFlag / StatusByteOneFlag and Linux uniwill-acpi.
 * The Win command is a toggle, not a desired state. Never retry a trigger. */
static int win_locked(struct device *dev)
{
	int v = read_locked(dev, 0x765);

	if (v < 0 || v >= 0xfe || !(v & BIT(5)))
		return -ENODEV;
	v = read_locked(dev, 0x768);
	return v < 0 || v >= 0xfe ? -EIO : v & 1;
}

static ssize_t win_lock_show(struct device *dev, struct device_attribute *attr,
			     char *buf)
{
	struct inou *ec = dev_get_drvdata(dev);
	int state;

	mutex_lock(&ec->lock);
	state = win_locked(dev);
	mutex_unlock(&ec->lock);
	if (state < 0)
		return state;
	return sysfs_emit(buf, "%d %d\n", state, allow_write);
}

static ssize_t win_lock_store(struct device *dev, struct device_attribute *attr,
			      const char *buf, size_t count)
{
	struct inou *ec = dev_get_drvdata(dev);
	int before, trigger, i, ret = -ESTALE;

	if (!allow_write || count != 1 || (buf[0] != '0' && buf[0] != '1'))
		return -EINVAL;
	before = buf[0] - '0';
	mutex_lock(&ec->lock);
	if (ec->win_ready && time_before(jiffies, ec->win_ready)) {
		ret = -EBUSY;
		goto out;
	}
	if (win_locked(dev) != before)
		goto out;
	trigger = read_locked(dev, 0x767);
	/* Only the persistent RGB fade bit may coexist with a new command. */
	if (trigger < 0 || (trigger & ~BIT(7))) {
		ret = -EBUSY;
		goto out;
	}
	ret = write_locked(dev, 0x767, trigger | BIT(0));
	ec->win_ready = jiffies + msecs_to_jiffies(1500);
	if (ret)
		goto out;
	ret = -EIO;
	/* Firmware can take a full status refresh (~1 s) under load. */
	for (i = 0; i < 32; i++) {
		if (read_locked(dev, 0x767) == trigger && win_locked(dev) == !before) {
			ret = 0;
			break;
		}
		msleep(20);
	}
out:
	mutex_unlock(&ec->lock);
	return ret ? ret : count;
}
static DEVICE_ATTR_ADMIN_RW(win_lock);
/* Linux uniwill-acpi: EC_ADDR_BIOS_OEM, FN_LOCK_STATUS. This is a
 * persistent bit in the live EC byte, not the Win toggle register. */
static ssize_t fn_lock_show(struct device *dev, struct device_attribute *attr,
			    char *buf)
{
	struct inou *ec = dev_get_drvdata(dev);
	int value;

	mutex_lock(&ec->lock);
	value = read_locked(dev, 0x74e);
	mutex_unlock(&ec->lock);
	if (value < 0 || value >= 0xfe)
		return -EIO;
	return sysfs_emit(buf, "%d %d\n", !!(value & BIT(4)), allow_write);
}

static ssize_t fn_lock_store(struct device *dev, struct device_attribute *attr,
			     const char *buf, size_t count)
{
	struct inou *ec = dev_get_drvdata(dev);
	int old, next, ret, value;

	if (!allow_write || count != 1 || (buf[0] != '0' && buf[0] != '1'))
		return -EINVAL;
	mutex_lock(&ec->lock);
	old = read_locked(dev, 0x74e);
	ret = -ESTALE;
	if (old < 0 || old >= 0xfe || !!(old & BIT(4)) != buf[0] - '0')
		goto out;
	next = old ^ BIT(4);
	if (next >= 0xfe)
		goto out;
	ret = write_locked(dev, 0x74e, next);
	value = read_locked(dev, 0x74e);
	if (ret || value != next) {
		if (read_locked(dev, 0x74e) == next &&
		    (write_locked(dev, 0x74e, old) || read_locked(dev, 0x74e) != old))
			dev_err(dev, "Fn restoration not confirmed\n");
		ret = -EIO;
	}
out:
	mutex_unlock(&ec->lock);
	return ret ? ret : count;
}
static DEVICE_ATTR_ADMIN_RW(fn_lock);

enum {
	KBD_CAP = 0x766,
	KBD_TRIGGER = 0x767,
	KBD_RED = 0x769,
	KBD_LEVEL = 0x78c,
};

/* LM_EC_RGB: RGB channels 0..50, four levels, firmware fade.
 * The trigger and level bytes also contain unrelated peripheral bits. */
struct kbd_state {
	u8 rgb[3], level, fade;
};

static bool kbd_valid(const struct kbd_state *s)
{
	return s->rgb[0] <= 50 && s->rgb[1] <= 50 && s->rgb[2] <= 50 &&
	       s->level <= 4 && s->fade <= 1;
}

static int kbd_read(struct device *dev, struct kbd_state *s)
{
	int v, i;

	v = read_locked(dev, KBD_CAP);
	if (v < 0 || v == 0xff || !(v & BIT(2)))
		return -ENODEV;
	for (i = 0; i < 3; i++) {
		v = read_locked(dev, KBD_RED + i);
		if (v < 0)
			return v;
		s->rgb[i] = v;
	}
	v = read_locked(dev, KBD_LEVEL);
	if (v < 0)
		return v;
	s->level = v >> 5;
	v = read_locked(dev, KBD_TRIGGER);
	if (v < 0 || v == 0xff)
		return -EIO;
	s->fade = !!(v & BIT(7));
	return kbd_valid(s) ? 0 : -EIO;
}

static int kbd_set(struct device *dev, const struct kbd_state *s,
		   bool color, bool brightness)
{
	struct kbd_state actual;
	int i, v, ret;

	if (color) {
		for (i = 0; i < 3; i++) {
			ret = write_locked(dev, KBD_RED + i, s->rgb[i]);
			if (ret)
				return ret;
		}
		v = read_locked(dev, KBD_TRIGGER);
		if (v < 0 || v == 0xff || (v & BIT(0)))
			return -EBUSY;
		v = (v & ~(BIT(7) | BIT(5))) | (s->fade ? BIT(7) : BIT(5));
		ret = write_locked(dev, KBD_TRIGGER, v);
		if (ret)
			return ret;
	}
	if (brightness) {
		v = read_locked(dev, KBD_LEVEL);
		if (v < 0 || (v >> 5) > 4)
			return -EIO;
		ret = write_locked(dev, KBD_LEVEL, (v & 15) | BIT(4) | (s->level << 5));
		if (ret)
			return ret;
	}
	for (i = 0; i < 3; i++) {
		if (!kbd_read(dev, &actual) && !memcmp(&actual, s, sizeof(actual)))
			return 0;
		msleep(20);
	}
	return -EIO;
}

static ssize_t keyboard_show(struct device *dev, struct device_attribute *attr,
			     char *buf)
{
	struct inou *ec = dev_get_drvdata(dev);
	struct kbd_state s;
	int ret;

	mutex_lock(&ec->lock);
	ret = kbd_read(dev, &s);
	mutex_unlock(&ec->lock);
	if (ret)
		return ret;
	return sysfs_emit(buf, "%*phN %u\n", (int)sizeof(s), &s, allow_write);
}

static ssize_t keyboard_store(struct device *dev, struct device_attribute *attr,
			      const char *buf, size_t count)
{
	struct inou *ec = dev_get_drvdata(dev);
	struct kbd_state old, expected, next;
	bool color, brightness;
	int ret;

	if (!allow_write || count != 20 ||
	    hex2bin((u8 *)&expected, buf, sizeof(expected)) ||
	    hex2bin((u8 *)&next, buf + 10, sizeof(next)) || !kbd_valid(&next))
		return -EINVAL;
	mutex_lock(&ec->lock);
	ret = kbd_read(dev, &old);
	if (ret)
		goto out;
	if (memcmp(&old, &expected, sizeof(old))) {
		ret = -ESTALE;
		goto out;
	}
	color = memcmp(old.rgb, next.rgb, 3) || old.fade != next.fade;
	brightness = old.level != next.level;
	ret = kbd_set(dev, &next, color, brightness);
	if (ret && kbd_set(dev, &old, color, brightness))
		dev_err(dev, "keyboard restoration not confirmed\n");
out:
	mutex_unlock(&ec->lock);
	return ret ? ret : count;
}
static DEVICE_ATTR_ADMIN_RW(keyboard);
static ssize_t fan_boost_show(struct device *dev, struct device_attribute *attr,
			      char *buf)
{
	struct inou *ec = dev_get_drvdata(dev);
	int value;

	mutex_lock(&ec->lock);
	value = read_locked(dev, MODE);
	mutex_unlock(&ec->lock);
	if (value < 0)
		return value;
	return sysfs_emit(buf, "%u\n", !!(value & BIT(6)));
}
static DEVICE_ATTR_ADMIN_RO(fan_boost);
INOU_BYTE(custom_byte, CUSTOM_727);
INOU_BYTE(pwm1_raw, PWM1);
INOU_BYTE(pwm2_raw, PWM2);
INOU_BYTE(gpu_temp, GPU_TEMP);
INOU_BYTE(fan_version, FAN_VERSION);
INOU_BYTE(fan_ctrl, FAN_CTRL);
INOU_BYTE(fan_split, SPLIT);
INOU_BYTE(fan_enable, ENABLE);

/* Keep the alternative ECSpec byte for diagnostic comparisons only. */
static ssize_t tach_sample_show(struct device *dev,
				struct device_attribute *attr, char *buf)
{
	static const u16 offsets[] = {
		MODE, MAIN_HI, MAIN_LO, MAIN_HI, SECOND_HI, SECOND_LO,
		SECOND_LO_ALT, SECOND_HI, MODE,
	};
	struct inou *ec = dev_get_drvdata(dev);
	int v[ARRAY_SIZE(offsets)];
	unsigned int i;

	mutex_lock(&ec->lock);
	for (i = 0; i < ARRAY_SIZE(offsets); i++) {
		v[i] = read_locked(dev, offsets[i]);
		if (v[i] < 0)
			break;
	}
	mutex_unlock(&ec->lock);
	if (i < ARRAY_SIZE(offsets))
		return v[i];
	if (v[0] != v[8] || v[1] != v[3] || v[4] != v[7])
		return -ENODATA;
	return sysfs_emit(buf, "%02x %02x %02x %02x %02x %02x\n",
			  v[0], v[1], v[2], v[4], v[5], v[6]);
}
static DEVICE_ATTR_ADMIN_RO(tach_sample);

/* uniwill-acpi: big-endian RPM, not PWM or a period counter. */
static int inou_rpm(struct device *dev, enum hwmon_sensor_types type,
		    u32 attr, int channel, long *value)
{
	struct inou *ec = dev_get_drvdata(dev);
	static const u16 base[] = { MAIN_HI, SECOND_HI };
	int hi, lo, check, ret = -ENODATA;

	if (type != hwmon_fan || attr != hwmon_fan_input ||
	    channel < 0 || channel >= ARRAY_SIZE(base))
		return -EOPNOTSUPP;
	mutex_lock(&ec->lock);
	hi = read_locked(ec->dev, base[channel]);
	lo = read_locked(ec->dev, base[channel] + 1);
	check = read_locked(ec->dev, base[channel]);
	if (hi < 0 || lo < 0 || check < 0) {
		ret = -EIO;
	} else if (hi == check && hi < 0xfe) {
		*value = (hi << 8) | lo;
		/* A permanently empty register is not a stopped fan. */
		if (*value)
			ec->tach_seen |= BIT(channel);
		if (ec->tach_seen & BIT(channel))
			ret = 0;
	}
	mutex_unlock(&ec->lock);
	return ret;
}

static umode_t inou_visible(const void *data, enum hwmon_sensor_types type,
			    u32 attr, int channel)
{
	return type == hwmon_fan && attr == hwmon_fan_input ? 0444 : 0;
}

static const struct hwmon_ops inou_hwmon_ops = {
	.is_visible = inou_visible,
	.read = inou_rpm,
};

static const struct hwmon_channel_info * const inou_channels[] = {
	HWMON_CHANNEL_INFO(fan, HWMON_F_INPUT, HWMON_F_INPUT),
	NULL
};

static const struct hwmon_chip_info inou_chip = {
	.ops = &inou_hwmon_ops,
	.info = inou_channels,
};

static int fan_flag_read(void *ctx, enum fan_flag flag)
{
	struct inou *ec = ctx;
	u16 offset = flag == FAN_ENABLE ? ENABLE : SPLIT;
	u8 mask = flag == FAN_ENABLE ? BIT(2) : BIT(7);
	int value;

	mutex_lock(&ec->lock);
	value = read_locked(ec->dev, offset);
	mutex_unlock(&ec->lock);
	if (value < 0)
		return value;
	if (value >= 0xfe)
		return -EIO;
	return !!(value & mask);
}

static int fan_flag_set(void *ctx, enum fan_flag flag, bool on)
{
	struct inou *ec = ctx;
	u16 offset = flag == FAN_ENABLE ? ENABLE : SPLIT;
	u8 mask = flag == FAN_ENABLE ? BIT(2) : BIT(7);
	int value, ret;

	mutex_lock(&ec->lock);
	value = read_locked(ec->dev, offset);
	if (value < 0)
		ret = value;
	else if (value >= 0xfe)
		ret = -EIO;
	else
		ret = write_locked(ec->dev, offset,
				   on ? value | mask : value & ~mask);
	mutex_unlock(&ec->lock);
	return ret;
}

/* PMSC checks CUME before TBME/UFME. Release manual control as well so
 * firmware can handle the next key press without a userspace listener. */
static int clear_bit_checked(struct device *dev, u16 offset, u8 mask)
{
	int v = read_locked(dev, offset), ret;

	if (v < 0 || v >= 0xfe)
		return -EIO;
	if (!(v & mask))
		return 0;
	ret = write_locked(dev, offset, v & ~mask);
	if (ret)
		return ret;
	v = read_locked(dev, offset);
	return v < 0 || (v & mask) ? -EIO : 0;
}

/* Linux uniwill-acpi FAN_MODE_BOOST and TUXEDO set_full_fan_mode.
 * The remaining SYSPOWER bits belong to the selected firmware mode. */
static int set_boost_locked(struct inou *ec, bool on)
{
	int old = read_locked(ec->dev, MODE), target, ret;

	lockdep_assert_held(&ec->lock);
	if (old < 0)
		return old;
	switch (old & ~BIT(6)) {
	case 0:
	case 0x10:
	case 0xa0:
		break;
	default:
		return -EIO;
	}
	target = on ? old | BIT(6) : old & ~BIT(6);
	if (old != target) {
		if (on)
			ec->boost_owned = true;
		ret = write_locked(ec->dev, MODE, target);
		if (ret)
			return ret;
		if (read_locked(ec->dev, MODE) != target)
			return -EIO;
	}
	if (!on)
		ec->boost_owned = false;
	return 0;
}

static int release_mode(void *ctx)
{
	struct inou *ec = ctx;
	int ret;

	mutex_lock(&ec->lock);
	ec->activated = false;
	if (ec->boost_owned) {
		ret = set_boost_locked(ec, false);
		if (ret) {
			mutex_unlock(&ec->lock);
			return ret;
		}
	}
	if (ec->guard.state == FAN_BOOST) {
		mutex_unlock(&ec->lock);
		return 0;
	}
	ret = ec->guard.state == FAN_KEYS ? 0 :
	      clear_bit_checked(ec->dev, CUSTOM_727, BIT(6));
	if (!ret)
		ret = clear_bit_checked(ec->dev, AP_OEM, BIT(0));
	mutex_unlock(&ec->lock);
	return ret;
}

static ssize_t oem_mode_store(struct device *dev, struct device_attribute *attr,
			      const char *buf, size_t count)
{
	struct inou *ec = dev_get_drvdata(dev);
	int old, ret = -EBUSY;
	u8 target;

	if (!allow_write)
		return -EPERM;
	if (sysfs_streq(buf, "balanced"))
		target = 0;
	else if (sysfs_streq(buf, "performance"))
		target = 0x10;
	else if (sysfs_streq(buf, "power-saver"))
		target = 0xa0;
	else
		return -EINVAL;
	mutex_lock(&ec->guard.lock);
	if (atomic_read(&lease_opened) || ec->guard.suspended ||
	    ec->guard.state != FAN_IDLE || fan_check(&ec->guard, FAN_ENABLE, false) ||
	    fan_check(&ec->guard, FAN_SPLIT, false))
		goto out;
	mutex_lock(&ec->lock);
	old = read_locked(dev, MODE);
	mutex_unlock(&ec->lock);
	ret = -EIO;
	if (old != 0 && old != 0x10 && old != 0xa0)
		goto out;
	ret = release_mode(ec);
	if (ret)
		goto out;
	mutex_lock(&ec->lock);
	if (old != target)
		ret = write_locked(dev, MODE, target);
	if (!ret && read_locked(dev, MODE) != target)
		ret = -EIO;
	mutex_unlock(&ec->lock);
out:
	mutex_unlock(&ec->guard.lock);
	return ret ? ret : count;
}
static DEVICE_ATTR_WO(oem_mode);

static const struct fan_ops inou_fan_ops = {
	.read = fan_flag_read,
	.set = fan_flag_set,
	.release_mode = release_mode,
};

static int fan_table_read_locked(struct device *dev, u8 *table)
{
	unsigned int i;
	int value;

	for (i = 0; i < FAN_TABLE_SIZE; i++) {
		value = read_locked(dev, 0x0f00 + i);
		if (value < 0)
			return value;
		table[i] = value;
	}
	return 0;
}

static int fan_table_write_block(struct device *dev, const u8 *table,
				 unsigned int first, unsigned int count)
{
	unsigned int i;
	int ret;

	for (i = first; i < first + count; i++) {
		ret = write_locked(dev, 0x0f00 + i, table[i]);
		if (ret)
			return ret;
		ret = read_locked(dev, 0x0f00 + i);
		if (ret < 0 || ret != table[i])
			return ret < 0 ? ret : -EIO;
	}
	return 0;
}

static int fan_table_write_locked(struct device *dev, const u8 *table)
{
	return fan_table_write_block(dev, table, 0, FAN_TABLE_SIZE);
}

static int fan_table_read(struct inou *ec, u8 *table)
{
	int ret;

	mutex_lock(&ec->lock);
	ret = fan_table_read_locked(ec->dev, table);
	mutex_unlock(&ec->lock);
	return ret;
}

static int fan_table_write(struct inou *ec, const u8 *table)
{
	int ret;

	mutex_lock(&ec->lock);
	ret = fan_table_write_locked(ec->dev, table);
	mutex_unlock(&ec->lock);
	return ret;
}

static int fan_restore_table(struct inou *ec, const u8 *table)
{
	u8 snapshot[FAN_TABLE_SIZE];
	int ret;

	ret = fan_table_read(ec, snapshot);
	if (ret)
		return ret;
	if (!memcmp(snapshot, table, FAN_TABLE_SIZE))
		return 0;
	return fan_table_write(ec, table);
}

/* Flags first, table second: with ENABLE and SPLIT clear the EC uses its
 * automatic curve and ignores the user table while it is restored.
 */
static int fan_restore_auto(struct inou *ec)
{
	int ret;

	ret = fan_stop(&ec->guard, false);
	if (ret)
		return ret;
	if (!ec->factory_valid)
		return 0;
	ret = fan_restore_table(ec, ec->factory);
	if (!ret)
		ec->factory_valid = false;
	return ret;
}

/* Default OEM FAN_V3 tables the vendor service writes during its EC
 * activation handshake (Uniwill Control Utility EcEngine.InitializeEc,
 * captured from the OEM service). The EC expects this sequence once before
 * it honours custom tables: without it the table and flag writes read back
 * fine while the fan control engine keeps its firmware curve.
 */
static const u8 oem_default_table[FAN_TABLE_SIZE] = {
	/* CPU temp end */
	48, 52, 56, 60, 64, 68, 72, 76, 80, 85, 255, 255, 255, 255, 255, 255,
	/* CPU temp start */
	0, 46, 50, 54, 58, 62, 66, 70, 74, 78, 82, 255, 255, 255, 255, 255,
	/* CPU fan speed */
	0, 64, 70, 80, 100, 110, 120, 140, 160, 180, 180, 180, 180, 180, 180, 180,
	/* GPU temp end */
	46, 50, 54, 58, 62, 66, 70, 74, 78, 81, 255, 255, 255, 255, 255, 255,
	/* GPU temp start */
	0, 44, 48, 52, 56, 60, 64, 68, 72, 76, 80, 255, 255, 255, 255, 255,
	/* GPU fan speed */
	0, 60, 70, 80, 102, 110, 120, 140, 160, 180, 180, 180, 180, 180, 180, 180,
};

static int ec_write_paced(struct inou *ec, u16 offset, u8 value, unsigned int pause_ms)
{
	int ret = write_locked(ec->dev, offset, value);

	if (!ret)
		msleep(pause_ms);
	return ret;
}

static int ec_or_paced(struct inou *ec, u16 offset, u8 bits, unsigned int pause_ms)
{
	int value = read_locked(ec->dev, offset);

	if (value < 0)
		return value;
	if ((value & bits) == bits)
		return 0;
	return ec_write_paced(ec, offset, value | bits, pause_ms);
}

static int ec_and_paced(struct inou *ec, u16 offset, u8 clear, unsigned int pause_ms)
{
	int value = read_locked(ec->dev, offset);

	if (value < 0)
		return value;
	if (!(value & clear))
		return 0;
	return ec_write_paced(ec, offset, value & ~clear, pause_ms);
}

/* Runs once per module load under ec->lock and leaves ENABLE and SPLIT clear
 * again, so the guard's idle state stays "controller uses its own curve".
 */
static int fan_ec_activate(struct inou *ec)
{
	struct device *dev = ec->dev;
	int value, ret;

	ret = ec_write_paced(ec, HANDSHAKE_709, 0x05, 50);
	if (ret)
		return ret;
	ret = ec_write_paced(ec, HANDSHAKE_708, 0x01, 50);
	if (ret)
		return ret;
	ret = ec_write_paced(ec, FEATURE_748, 0x81, 50);
	if (ret)
		return ret;
	ret = ec_or_paced(ec, POWER_726, 0x80, 50);
	if (ret)
		return ret;
	ret = ec_or_paced(ec, CUSTOM_727, 0x40, 50);
	if (ret)
		return ret;
	/* Per-fan tables on, Whisper Mode off (request bit set, switch clear). */
	value = read_locked(dev, SPLIT);
	if (value < 0)
		return value;
	ret = ec_write_paced(ec, SPLIT, ((value | 0x80) & ~0x20) | 0x40, 50);
	if (ret)
		return ret;
	ret = ec_and_paced(ec, ENABLE, 0x03, 50);
	if (ret)
		return ret;
	ret = fan_table_write_block(dev, oem_default_table, 0, FAN_TABLE_SIZE / 2);
	if (ret)
		return ret;
	msleep(150);
	ret = fan_table_write_block(dev, oem_default_table, FAN_TABLE_SIZE / 2,
				    FAN_TABLE_SIZE / 2);
	if (ret)
		return ret;
	ret = ec_write_paced(ec, FAN_CURVE_7C7, 0x0c, 50);
	if (ret)
		return ret;
	ret = ec_write_paced(ec, ENABLE, 0x04, 50);
	if (ret)
		return ret;
	ret = ec_write_paced(ec, BIOS_CTRL, 0x41, 50);
	if (ret)
		return ret;
	/* Custom tables are honoured only while AP_OEM bit0 is set. */
	ret = ec_or_paced(ec, AP_OEM, 0x01, 50);
	if (ret)
		return ret;
	ret = ec_and_paced(ec, ENABLE, 0x04, 50);
	if (ret)
		return ret;
	ret = ec_and_paced(ec, SPLIT, 0x80, 50);
	if (ret)
		return ret;
	ec->activated = true;
	return 0;
}

static int fan_apply_staged(struct inou *ec)
{
	u8 previous[FAN_TABLE_SIZE];
	u8 table[FAN_TABLE_SIZE];
	int ret;

	// Never edit the live EC table while our custom curve owns the flags.
	mutex_lock(&ec->guard.lock);
	if ((ec->guard.state != FAN_IDLE && ec->guard.state != FAN_KEYS) ||
	    ec->guard.suspended) {
		mutex_unlock(&ec->guard.lock);
		return -EBUSY;
	}
	mutex_unlock(&ec->guard.lock);
	mutex_lock(&ec->lock);
	if (!ec->staged_valid) {
		mutex_unlock(&ec->lock);
		return -EINVAL;
	}
	memcpy(table, ec->staged, sizeof(table));
	mutex_unlock(&ec->lock);

	ret = fan_table_read(ec, previous);
	if (ret)
		return ret;
	/* Keep AP_OEM asserted across K -> A. Dropping the key lease here
	 * would let firmware process presses during the multi-second upload. */
	mutex_lock(&ec->guard.lock);
	if (ec->guard.suspended || (ec->guard.state != FAN_IDLE &&
				    ec->guard.state != FAN_KEYS)) {
		mutex_unlock(&ec->guard.lock);
		return -EBUSY;
	}
	if (ec->guard.state == FAN_KEYS) {
		if (ec->boost_owned) {
			mutex_lock(&ec->lock);
			ret = set_boost_locked(ec, false);
			mutex_unlock(&ec->lock);
			if (ret) {
				mutex_unlock(&ec->guard.lock);
				return ret;
			}
		}
		ec->guard.state = FAN_IDLE;
		cancel_delayed_work(&ec->guard.watchdog);
		module_put(THIS_MODULE);
	}
	mutex_unlock(&ec->guard.lock);
	if (!READ_ONCE(ec->activated)) {
		mutex_lock(&ec->lock);
		if (!ec->activated)
			ret = fan_ec_activate(ec);
		mutex_unlock(&ec->lock);
		if (ret)
			goto rollback;
	}
	ret = fan_table_write(ec, table);
	if (ret)
		goto rollback;
	/* A cold EC can normalize SYSPOWER during initialization. Compare
	 * heartbeats against the confirmed post-activation state only. */
	mutex_lock(&ec->lock);
	ec->base_mode = read_locked(ec->dev, MODE);
	ret = read_locked(ec->dev, CUSTOM_727);
	mutex_unlock(&ec->lock);
	if (ret < 0 || ret >= 0xfe || !(ret & BIT(6)) ||
	    (ec->base_mode != 0 && ec->base_mode != 0x10 && ec->base_mode != 0xa0)) {
		dev_warn(ec->dev, "custom activation rejected: mode=%d custom=%d\n",
			 ec->base_mode, ret);
		ret = -EIO;
		goto rollback;
	}
	ec->key_sequence = atomic_read(&mode_keys);
	ret = fan_begin(&ec->guard);
	if (ret)
		goto rollback;

	mutex_lock(&ec->lock);
	if (!ec->factory_valid) {
		memcpy(ec->factory, previous, sizeof(ec->factory));
		ec->factory_valid = true;
	}
	ec->staged_valid = false;
	mutex_unlock(&ec->lock);
	return 0;

rollback:
	if (!fan_flag_set(ec, FAN_ENABLE, false) &&
	    !fan_check(&ec->guard, FAN_ENABLE, false)) {
		fan_flag_set(ec, FAN_SPLIT, false);
		release_mode(ec);
		fan_restore_table(ec, previous);
	}
	return ret;
}

static int fan_open(struct inode *inode, struct file *file)
{
	struct inou *ec = READ_ONCE(inou_ec);
	int ret = 0;

	if (!allow_write)
		return -EPERM;
	if (!ec)
		return -ENODEV;
	if (atomic_cmpxchg(&lease_opened, 0, 1))
		return -EBUSY;
	if (!try_module_get(THIS_MODULE)) {
		atomic_set(&lease_opened, 0);
		return -ENODEV;
	}
	mutex_lock(&ec->guard.lock);
	if (ec->guard.state != FAN_IDLE)
		ret = -EBUSY;
	mutex_unlock(&ec->guard.lock);
	if (ret) {
		module_put(THIS_MODULE);
		atomic_set(&lease_opened, 0);
		return ret;
	}
	file->private_data = ec;
	return 0;
}

static int fan_release(struct inode *inode, struct file *file)
{
	struct inou *ec = file->private_data;
	int ret;

	ret = fan_restore_auto(ec);
	if (ret)
		dev_warn(ec->dev, "fan restore on close failed: %d\n", ret);
	atomic_set(&lease_opened, 0);
	file->private_data = NULL;
	module_put(THIS_MODULE);
	return 0;
}

/* Receive B0 while leaving the stock mode and both fan flags untouched.
 * The existing watchdog returns the key to firmware on loss of the owner. */
static int key_lease(struct inou *ec)
{
	struct fan_guard *g = &ec->guard;
	int ret = -EBUSY, value;

	mutex_lock(&g->lock);
	if (g->suspended || (g->state != FAN_IDLE && g->state != FAN_KEYS))
		goto out;
	if (g->state == FAN_IDLE) {
		if (fan_check(g, FAN_ENABLE, false) || fan_check(g, FAN_SPLIT, false))
			goto out;
		mutex_lock(&ec->lock);
		value = read_locked(ec->dev, CUSTOM_727);
		if (value >= 0 && !(value & BIT(6)))
			value = read_locked(ec->dev, AP_OEM);
		else
			value = -EBUSY;
		if (value < 0 || value >= 0xfe || (value & BIT(0)) ||
		    !try_module_get(THIS_MODULE)) {
			mutex_unlock(&ec->lock);
			goto out;
		}
		g->state = FAN_KEYS;
		ret = write_locked(ec->dev, AP_OEM, value | BIT(0));
		if (!ret && read_locked(ec->dev, AP_OEM) != (value | BIT(0)))
			ret = -EIO;
		mutex_unlock(&ec->lock);
		if (ret) {
			fan_restore_locked(g);
			goto out;
		}
	}
	g->deadline = jiffies + g->timeout;
	mod_delayed_work(system_wq, &g->watchdog, g->timeout);
	ret = 0;
out:
	mutex_unlock(&g->lock);
	return ret;
}

static int fan_boost(struct inou *ec, bool on)
{
	struct fan_guard *g = &ec->guard;
	int ret = -EBUSY;

	mutex_lock(&g->lock);
	if (g->suspended || g->state == FAN_RECOVERING)
		goto out;
	/* A stock system without a saved curve has no key or fan lease. */
	if (g->state == FAN_IDLE) {
		if (!on || fan_check(g, FAN_ENABLE, false) ||
		    fan_check(g, FAN_SPLIT, false) || !try_module_get(THIS_MODULE))
			goto out;
		g->state = FAN_BOOST;
	}
	mutex_lock(&ec->lock);
	ret = set_boost_locked(ec, on);
	if (ret && on && ec->boost_owned)
		set_boost_locked(ec, false);
	mutex_unlock(&ec->lock);
	if (g->state == FAN_BOOST) {
		if (ret || !on) {
			int restore = fan_restore_locked(g);

			if (!ret)
				ret = restore;
		} else {
			g->deadline = jiffies + g->timeout;
			mod_delayed_work(system_wq, &g->watchdog, g->timeout);
		}
	}
out:
	mutex_unlock(&g->lock);
	return ret;
}

static ssize_t fan_write(struct file *file, const char __user *data,
			 size_t count, loff_t *ppos)
{
	struct inou *ec = file->private_data;
	u8 buffer[FAN_TABLE_SIZE];
	u8 command;
	int ret;

	if (count == FAN_TABLE_SIZE) {
		if (copy_from_user(buffer, data, count))
			return -EFAULT;
		mutex_lock(&ec->lock);
		memcpy(ec->staged, buffer, FAN_TABLE_SIZE);
		ec->staged_valid = true;
		mutex_unlock(&ec->lock);
		return count;
	}
	if (count != 1)
		return -EINVAL;
	if (copy_from_user(&command, data, 1))
		return -EFAULT;

	switch (command) {
	case 'B':
	case 'b':
		ret = fan_boost(ec, command == 'B');
		return ret ? ret : count;
	case 'K':
		ret = key_lease(ec);
		return ret ? ret : count;
	case 'A':
		ret = fan_apply_staged(ec);
		return ret ? ret : count;
	case 'P':
		mutex_lock(&ec->guard.lock);
		if (ec->guard.state == FAN_BOOST) {
			mutex_lock(&ec->lock);
			ret = read_locked(ec->dev, MODE);
			mutex_unlock(&ec->lock);
			if (ret >= 0 && (ret & BIT(6)) &&
			    time_before(jiffies, ec->guard.deadline)) {
				ec->guard.deadline = jiffies + ec->guard.timeout;
				ret = 0;
			} else {
				ret = fan_restore_locked(&ec->guard) ?: -ESTALE;
			}
			mutex_unlock(&ec->guard.lock);
			return ret ? ret : count;
		}
		mutex_unlock(&ec->guard.lock);
		mutex_lock(&ec->lock);
		ret = read_locked(ec->dev, MODE);
		if (ret >= 0 && ec->boost_owned)
			ret &= ~BIT(6);
		mutex_unlock(&ec->lock);
		if (ret != ec->base_mode)
			dev_warn(ec->dev, "mode changed during cooling: %d -> %d\n",
				 ec->base_mode, ret);
		if (ret != ec->base_mode || atomic_read(&mode_keys) != ec->key_sequence)
			return fan_restore_auto(ec) ?: -ESTALE;
		ret = fan_heartbeat(&ec->guard);
		return ret ? ret : count;
	case 'R':
		ret = fan_restore_auto(ec);
		return ret ? ret : count;
	default:
		return -EINVAL;
	}
}

static const struct file_operations fan_fops = {
	.owner = THIS_MODULE,
	.open = fan_open,
	.release = fan_release,
	.write = fan_write,
	.llseek = noop_llseek,
};

static struct miscdevice fan_misc = {
	.minor = MISC_DYNAMIC_MINOR,
	.name = "mechrevo-fan",
	.fops = &fan_fops,
	.mode = 0600,
};

/* Verified INOU charge-limit protocol: the live threshold alone is ignored
 * until the platform state byte is temporarily moved from its original value
 * to 0x04. The gate bit is the EC's acknowledgement, not a write target.
 * Every step is guarded by a readback and rolled back on failure.
 */
static int charge_write_state_locked(struct inou *ec, u8 state)
{
	int ret;

	lockdep_assert_held(&ec->lock);
	ret = write_ec_locked(ec->dev, CHARGE_STATE, state);
	if (ret)
		return ret;
	ret = read_locked(ec->dev, CHARGE_STATE);
	if (ret < 0)
		return ret;
	return ret == state ? 0 : -EIO;
}

static int charge_wait_gate_locked(struct inou *ec, bool enabled)
{
	int i, gate;

	lockdep_assert_held(&ec->lock);
	for (i = 0; i < 100; i++) {
		gate = read_locked(ec->dev, CHARGE_GATE);
		if (gate < 0)
			return gate;
		if (!!(gate & CHARGE_GATE_ON) == enabled)
			return 0;
		msleep(50);
	}
	return -ETIMEDOUT;
}

static void charge_rollback_locked(struct inou *ec, u8 ctrl)
{
	int ret;

	lockdep_assert_held(&ec->lock);
	ret = write_ec_locked(ec->dev, CHARGE_STATE, ec->charge_state_orig);
	if (ret)
		dev_warn(ec->dev, "charge gate rollback failed: %d\n", ret);
	ret = write_ec_locked(ec->dev, CHARGE_LIMIT, ctrl);
	if (ret)
		dev_warn(ec->dev, "charge limit rollback failed: %d\n", ret);
}

static int charge_set_locked(struct inou *ec, unsigned int value)
{
	int gate, state, ctrl, ret;
	u8 old_ctrl, old_low;

	lockdep_assert_held(&ec->lock);
	if (!ec->charge_supported || value < 1 || value > 100)
		return -EINVAL;

	gate = read_locked(ec->dev, CHARGE_GATE);
	state = read_locked(ec->dev, CHARGE_STATE);
	ctrl = read_locked(ec->dev, CHARGE_LIMIT);
	if (gate < 0 || state < 0 || ctrl < 0)
		return -EIO;
	old_ctrl = ctrl;
	old_low = ctrl & CHARGE_LIMIT_MASK;
	if (old_low > 100)
		return -EIO;

	if (gate & CHARGE_GATE_ON) {
		if (!ec->charge_active || state != CHARGE_STATE_ON)
			return -EBUSY;
	} else {
		if (state != ec->charge_state_orig)
			return -EBUSY;
		if (ec->charge_active)
			ec->charge_active = false;
	}

	if (value == 100) {
		if (ec->charge_active) {
			ret = charge_write_state_locked(ec, ec->charge_state_orig);
			if (ret)
				return ret;
			ret = charge_wait_gate_locked(ec, false);
			if (ret)
				return ret;
		}
		ret = write_ec_locked(ec->dev, CHARGE_LIMIT, 100);
		if (ret)
			return ret;
		ret = read_locked(ec->dev, CHARGE_LIMIT);
		if (ret < 0)
			return ret;
		if ((ret & CHARGE_LIMIT_MASK) != 100) {
			write_ec_locked(ec->dev, CHARGE_LIMIT, old_ctrl);
			return -EIO;
		}
		ec->charge_active = false;
		ec->charge_threshold = 100;
		return 0;
	}

	ret = write_ec_locked(ec->dev, CHARGE_LIMIT,
			   (ctrl & CHARGE_REACHED) | value);
	if (ret)
		return ret;
	ret = read_locked(ec->dev, CHARGE_LIMIT);
	if (ret < 0)
		return ret;
	if ((ret & CHARGE_LIMIT_MASK) != value) {
		write_ec_locked(ec->dev, CHARGE_LIMIT, old_ctrl);
		return -EIO;
	}

	if (!ec->charge_active) {
		ret = charge_write_state_locked(ec, CHARGE_STATE_ON);
		if (ret) {
			charge_rollback_locked(ec, old_ctrl);
			return ret;
		}
		ret = charge_wait_gate_locked(ec, true);
		if (ret) {
			charge_rollback_locked(ec, old_ctrl);
			return ret;
		}
		ret = read_locked(ec->dev, CHARGE_STATE);
		if (ret < 0 || ret != CHARGE_STATE_ON) {
			charge_rollback_locked(ec, old_ctrl);
			return ret < 0 ? ret : -EIO;
		}
		ret = read_locked(ec->dev, CHARGE_LIMIT);
		if (ret < 0 || (ret & CHARGE_LIMIT_MASK) != value) {
			charge_rollback_locked(ec, old_ctrl);
			return ret < 0 ? ret : -EIO;
		}
		ec->charge_active = true;
	} else {
		ret = read_locked(ec->dev, CHARGE_GATE);
		if (ret < 0 || !(ret & CHARGE_GATE_ON)) {
			write_ec_locked(ec->dev, CHARGE_LIMIT, old_ctrl);
			return ret < 0 ? ret : -EIO;
		}
	}
	ec->charge_threshold = value;
	return 0;
}

static ssize_t charge_limit_show(struct device *battery,
				 struct device_attribute *attr, char *buf)
{
	struct inou *ec = container_of(attr, struct inou, charge_attr);
	int value;

	if (!ec->charge_supported)
		return -ENODEV;
	mutex_lock(&ec->lock);
	value = read_locked(ec->dev, CHARGE_LIMIT);
	mutex_unlock(&ec->lock);
	if (value < 0)
		return value;
	value &= CHARGE_LIMIT_MASK;
	if (value > 100)
		return -EIO;
	if (!value)
		value = 100;
	return sysfs_emit(buf, "%d\n", value);
}

static ssize_t charge_limit_store(struct device *battery,
				  struct device_attribute *attr,
				  const char *buf, size_t count)
{
	struct inou *ec = container_of(attr, struct inou, charge_attr);
	unsigned int value;
	int ret;

	if (!ec->charge_supported)
		return -ENODEV;
	ret = kstrtouint(buf, 10, &value);
	if (ret)
		return ret;
	if (value < 1 || value > 100)
		return -EINVAL;
	mutex_lock(&ec->lock);
	ret = charge_set_locked(ec, value);
	mutex_unlock(&ec->lock);
	return ret ? ret : count;
}

static int charge_battery_add(struct power_supply *battery,
			      struct acpi_battery_hook *hook)
{
	struct inou *ec = container_of(hook, struct inou, charge_hook);
	struct inou_battery *entry;
	int ret;

	entry = kzalloc(sizeof(*entry), GFP_KERNEL);
	if (!entry)
		return -ENOMEM;
	ret = device_create_file(&battery->dev, &ec->charge_attr);
	if (ret) {
		kfree(entry);
		return ret;
	}
	entry->battery = battery;
	mutex_lock(&ec->charge_batteries_lock);
	list_add_tail(&entry->head, &ec->charge_batteries);
	mutex_unlock(&ec->charge_batteries_lock);
	return 0;
}

static int charge_battery_remove(struct power_supply *battery,
				 struct acpi_battery_hook *hook)
{
	struct inou *ec = container_of(hook, struct inou, charge_hook);
	struct inou_battery *entry, *tmp;
	bool found = false;

	mutex_lock(&ec->charge_batteries_lock);
	list_for_each_entry_safe(entry, tmp, &ec->charge_batteries, head) {
		if (entry->battery == battery) {
			list_del(&entry->head);
			kfree(entry);
			found = true;
			break;
		}
	}
	mutex_unlock(&ec->charge_batteries_lock);
	if (found)
		device_remove_file(&battery->dev, &ec->charge_attr);
	return 0;
}

static void charge_probe_locked(struct inou *ec)
{
	int ctrl, gate, state, romid;

	lockdep_assert_held(&ec->lock);
	ec->charge_supported = false;
	ctrl = read_locked(ec->dev, CHARGE_LIMIT);
	gate = read_locked(ec->dev, CHARGE_GATE);
	state = read_locked(ec->dev, CHARGE_STATE);
	romid = read_locked(ec->dev, CHARGE_ROMID);
	if (ctrl < 0 || gate < 0 || state < 0 || romid < 0)
		return;
	if ((ctrl & CHARGE_LIMIT_MASK) > 100 || (gate & CHARGE_GATE_ON) ||
	    state != CHARGE_STATE_ORIG || romid != CHARGE_ROMID_ORIG)
		return;
	if (!acpi_has_method(ACPI_HANDLE(ec->dev), "ECRW"))
		return;
	ec->charge_supported = true;
	ec->charge_state_orig = state;
	ec->charge_limit_orig = ctrl & CHARGE_LIMIT_MASK;
	ec->charge_threshold = ec->charge_limit_orig ? ec->charge_limit_orig : 100;
	ec->charge_active = false;
}

static void charge_restore(struct inou *ec)
{
	int ctrl, gate, state, ret, target;

	if (!ec->charge_supported)
		return;
	mutex_lock(&ec->lock);
	if (!ec->charge_active) {
		mutex_unlock(&ec->lock);
		return;
	}
	state = read_locked(ec->dev, CHARGE_STATE);
	gate = read_locked(ec->dev, CHARGE_GATE);
	if (state < 0 || gate < 0) {
		dev_warn(ec->dev, "charge restore read failed\n");
		mutex_unlock(&ec->lock);
		return;
	}
	if (state == CHARGE_STATE_ON || (gate & CHARGE_GATE_ON)) {
		ret = charge_write_state_locked(ec, ec->charge_state_orig);
		if (!ret)
			ret = charge_wait_gate_locked(ec, false);
		if (ret)
			dev_warn(ec->dev, "charge disable on remove failed: %d\n", ret);
	}
	ctrl = read_locked(ec->dev, CHARGE_LIMIT);
	if (ctrl >= 0 && (ctrl & CHARGE_LIMIT_MASK) <= 100) {
		target = (ctrl & CHARGE_REACHED) | ec->charge_limit_orig;
		if (target != ctrl) {
			ret = write_ec_locked(ec->dev, CHARGE_LIMIT, target);
			if (ret)
				dev_warn(ec->dev, "charge limit restore failed: %d\n", ret);
		}
	}
	ec->charge_active = false;
	mutex_unlock(&ec->lock);
}

static void charge_resume(struct inou *ec)
{
	int gate, state, ret;

	if (!ec->charge_supported)
		return;
	mutex_lock(&ec->lock);
	if (!ec->charge_active) {
		mutex_unlock(&ec->lock);
		return;
	}
	gate = read_locked(ec->dev, CHARGE_GATE);
	state = read_locked(ec->dev, CHARGE_STATE);
	if (gate < 0 || state < 0) {
		dev_warn(ec->dev, "charge state unavailable after resume\n");
		ec->charge_active = false;
		mutex_unlock(&ec->lock);
		return;
	}
	if (gate & CHARGE_GATE_ON) {
		if (state != CHARGE_STATE_ON)
			ec->charge_active = false;
	} else {
		if (state != ec->charge_state_orig) {
			dev_warn(ec->dev, "unexpected charge state 0x%02x after resume\n",
				 state);
			ec->charge_active = false;
			mutex_unlock(&ec->lock);
			return;
		}
		ec->charge_active = false;
	}
	ret = charge_set_locked(ec, ec->charge_threshold);
	if (ret)
		dev_warn(ec->dev, "charge limit restore after resume failed: %d\n",
			 ret);
	mutex_unlock(&ec->lock);
}

static int inou_sleep_event(struct notifier_block *nb, unsigned long event,
			    void *data)
{
	struct inou *ec = READ_ONCE(inou_ec);
	int ret;

	if (!ec)
		return NOTIFY_OK;
	switch (event) {
	case PM_SUSPEND_PREPARE:
	case PM_HIBERNATION_PREPARE:
		ret = fan_stop(&ec->guard, true);
		if (ret)
			return notifier_from_errno(ret);
		break;
	case PM_POST_SUSPEND:
	case PM_POST_HIBERNATION:
		fan_resume(&ec->guard);
		charge_resume(ec);
		break;
	}
	return NOTIFY_OK;
}

static struct notifier_block inou_pm = {
	.notifier_call = inou_sleep_event,
};

static struct attribute *inou_attrs[] = {
	&dev_attr_win_lock.attr, &dev_attr_fn_lock.attr,
	&dev_attr_keyboard.attr,
	&dev_attr_mux_status.attr,
	&dev_attr_fan_boost.attr,
	&dev_attr_mode_keys.attr,
	&dev_attr_oem_mode.attr, &dev_attr_custom_byte.attr,
	&dev_attr_mode_byte.attr, &dev_attr_pwm1_raw.attr, &dev_attr_pwm2_raw.attr,
	&dev_attr_gpu_temp.attr, &dev_attr_fan_ctrl.attr, &dev_attr_fan_split.attr,
	&dev_attr_fan_enable.attr, &dev_attr_fan_version.attr,
	&dev_attr_tach_sample.attr, NULL,
};
static const struct attribute_group inou_group = {
	.attrs = inou_attrs,
};
static const struct attribute_group *inou_groups[] = {
	&inou_group,
	NULL,
};

static void release_mem(void *data)
{
	struct resource *mem = data;

	release_mem_region(mem->start, resource_size(mem));
}

static int inou_probe(struct platform_device *pdev)
{
	struct device *dev = &pdev->dev;
	struct resource *mem = platform_get_resource(pdev, IORESOURCE_MEM, 0);
	struct inou *ec;
	int ret;

	if (!ACPI_HANDLE(dev) || !acpi_has_method(ACPI_HANDLE(dev), "ECRR") ||
	    !mem || !mem->start || mem->end < mem->start ||
	    resource_size(mem) <= ENABLE ||
	    platform_get_resource(pdev, IORESOURCE_MEM, 1))
		return -ENODEV;
	if (READ_ONCE(inou_ec))
		return -EBUSY;
	ec = devm_kzalloc(dev, sizeof(*ec), GFP_KERNEL);
	if (!ec)
		return -ENOMEM;
	if (!request_mem_region_exclusive(mem->start, resource_size(mem),
					  dev_driver_string(dev)))
		return -EBUSY;
	ret = devm_add_action_or_reset(dev, release_mem, mem);
	if (ret)
		return ret;
	ret = register_pm_notifier(&inou_pm);
	if (ret)
		return ret;
	ec->mem = mem;
	ec->dev = dev;
	mutex_init(&ec->lock);
	mutex_init(&ec->charge_batteries_lock);
	INIT_LIST_HEAD(&ec->charge_batteries);
	INIT_LIST_HEAD(&ec->charge_hook.list);
	fan_guard_init(&ec->guard, &inou_fan_ops, ec, FAN_TIMEOUT_MS);
	platform_set_drvdata(pdev, ec);
	mutex_lock(&ec->lock);
	ret = read_locked(dev, FAN_CTRL);
	/* No probe writes: require unambiguous FAN_V3 (not FAN3P5),
	 * two matching reads, a complete table window, and the AML writer.
	 * The operation-specific guards still apply after activation.
	 */
	if (auto_write && !allow_write && ret >= 0 && ret < 0xfe &&
	    (ret & (BIT(6) | BIT(1))) == BIT(6) &&
	    resource_size(mem) >= 0xf00 + FAN_TABLE_SIZE &&
	    acpi_has_method(ACPI_HANDLE(dev), "ECRW")) {
		int version = read_locked(dev, FAN_VERSION);
		int mode = read_locked(dev, MODE);

		if (version >= 0 && version < 0xfe && (version & BIT(3)) &&
		    (mode == 0 || mode == 0x10 || mode == 0xa0) &&
		    read_locked(dev, FAN_VERSION) == version &&
		    read_locked(dev, FAN_CTRL) == ret)
			allow_write = true;
	}
	charge_probe_locked(ec);
	mutex_unlock(&ec->lock);
	if (ret >= 0 && ret < 0xfe && (ret & BIT(6))) {
		struct device *hwmon;

		hwmon = devm_hwmon_device_register_with_info(dev, "mechrevo_inou",
							     ec, &inou_chip, NULL);
		if (IS_ERR(hwmon))
			dev_warn(dev, "tachometers unavailable: %ld\n", PTR_ERR(hwmon));
	}
	if (ec->charge_supported) {
		sysfs_attr_init(&ec->charge_attr.attr);
		ec->charge_attr.attr.name = "charge_control_end_threshold";
		ec->charge_attr.attr.mode = 0644;
		ec->charge_attr.show = charge_limit_show;
		ec->charge_attr.store = charge_limit_store;
		ec->charge_hook.name = "Mechrevo INOU charge limit";
		ec->charge_hook.add_battery = charge_battery_add;
		ec->charge_hook.remove_battery = charge_battery_remove;
	}
	WRITE_ONCE(inou_ec, ec);
	if (ec->charge_supported)
		battery_hook_register(&ec->charge_hook);
	return 0;
}

static void inou_remove(struct platform_device *pdev)
{
	struct inou *ec = platform_get_drvdata(pdev);
	int ret;

	if (!ec)
		return;
	if (READ_ONCE(inou_ec) == ec) {
		if (ec->charge_supported)
			battery_hook_unregister(&ec->charge_hook);
		ret = fan_stop(&ec->guard, false);
		if (ret)
			dev_warn(ec->dev, "fan restore on remove failed: %d\n", ret);
		cancel_delayed_work_sync(&ec->guard.watchdog);
		unregister_pm_notifier(&inou_pm);
		charge_restore(ec);
		WRITE_ONCE(inou_ec, NULL);
	}
}

static const struct acpi_device_id inou_ids[] = {
	{ "INOU0000" }, {}
};

static struct platform_driver inou_driver = {
	.probe = inou_probe,
	.remove = inou_remove,
	.driver = {
		.name = "mechrevo-inou",
		.acpi_match_table = inou_ids,
		.dev_groups = inou_groups,
		.suppress_bind_attrs = true,
	},
};

/* Linux uniwill-wmi.h: PERFORMANCE_MODE_TOGGLE. Never cycle twice:
 * only leave an active lease, keep the firmware-selected mode. */
static void mode_notify(struct wmi_device *wdev, union acpi_object *obj)
{
	if (obj && obj->type == ACPI_TYPE_INTEGER && obj->integer.value == 0xb0)
		atomic_inc(&mode_keys);
}

static const struct wmi_device_id mode_ids[] = {
	{ "ABBC0F72-8EA1-11D1-00A0-C90629100000", NULL }, {}
};
static struct wmi_driver mode_driver = {
	.driver.name = "mechrevo-mode-key",
	.id_table = mode_ids,
	.notify = mode_notify,
};
static bool mode_registered;

static int __init inou_init(void)
{
	int ret;

	ret = misc_register(&fan_misc);
	if (ret)
		return ret;
	ret = platform_driver_register(&inou_driver);
	if (ret)
		misc_deregister(&fan_misc);
	else if (allow_write && READ_ONCE(inou_ec))
		mode_registered = !wmi_driver_register(&mode_driver);
	return ret;
}

static void __exit inou_exit(void)
{
	if (mode_registered)
		wmi_driver_unregister(&mode_driver);
	platform_driver_unregister(&inou_driver);
	misc_deregister(&fan_misc);
}

module_init(inou_init);
module_exit(inou_exit);
MODULE_LICENSE("GPL");
MODULE_DESCRIPTION("Mechrevo INOU EC diagnostics and guarded controls");
