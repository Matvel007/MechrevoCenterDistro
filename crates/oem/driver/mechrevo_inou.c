// SPDX-License-Identifier: GPL-2.0-only
// INOU transport. Read-only by default; guarded FAN_V3 writer is opt-in.
#include <linux/acpi.h>
#include <linux/delay.h>
#include <linux/fs.h>
#include <linux/ioport.h>
#include <linux/miscdevice.h>
#include <linux/module.h>
#include <linux/platform_device.h>
#include <linux/suspend.h>
#include <linux/uaccess.h>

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
	FEATURE_748 = 0x748,
	MODE = 0x751,
	PWM1 = 0x75b,
	PWM2 = 0x75c,
	FAN_VERSION = 0x782,
	FAN_CTRL = 0x78e,
	SPLIT = 0x7c5,
	ENABLE = 0x7c6,
	FAN_CURVE_7C7 = 0x7c7,
};

#define FAN_TABLE_SIZE 0x60
#define FAN_TIMEOUT_MS 5000

struct inou {
	struct mutex lock;
	struct resource *mem;
	struct device *dev;
	struct fan_guard guard;
	u8 staged[FAN_TABLE_SIZE];
	u8 factory[FAN_TABLE_SIZE];
	bool staged_valid;
	bool factory_valid;
	bool activated;
};

static struct inou *inou_ec;
static atomic_t lease_opened = ATOMIC_INIT(0);

static bool allow_write;
module_param(allow_write, bool, 0600);
MODULE_PARM_DESC(allow_write, "Enable guarded FAN_V3 table writes");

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

static int write_locked(struct device *dev, u16 offset, u8 value)
{
	struct inou *ec = dev_get_drvdata(dev);
	union acpi_object args[2] = {
		{ .integer = { .type = ACPI_TYPE_INTEGER, .value = offset } },
		{ .integer = { .type = ACPI_TYPE_INTEGER, .value = value } },
	};
	struct acpi_object_list list = { .count = ARRAY_SIZE(args), .pointer = args };

	if (!allow_write || offset >= resource_size(ec->mem))
		return -EPERM;
	lockdep_assert_held(&ec->lock);
	if (ACPI_FAILURE(acpi_evaluate_object(ACPI_HANDLE(dev), "ECRW", &list, NULL)))
		return -EIO;
	usleep_range(6000, 12000);
	return 0;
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
INOU_BYTE(pwm1_raw, PWM1);
INOU_BYTE(pwm2_raw, PWM2);
INOU_BYTE(gpu_temp, GPU_TEMP);
INOU_BYTE(fan_version, FAN_VERSION);
INOU_BYTE(fan_ctrl, FAN_CTRL);
INOU_BYTE(fan_split, SPLIT);
INOU_BYTE(fan_enable, ENABLE);

/* Linux uniwill-acpi and ECSpec disagree about the second low byte.
 * Report raw samples only; reject a high-byte rollover or mode transition.
 */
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

static const struct fan_ops inou_fan_ops = {
	.read = fan_flag_read,
	.set = fan_flag_set,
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
	return fan_restore_table(ec, ec->factory);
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
	ret = ec_write_paced(ec, SPLIT, (value | 0x80) & ~0x20 | 0x40, 50);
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
	if (ec->guard.state != FAN_IDLE || ec->guard.suspended) {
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
	if (!READ_ONCE(ec->activated)) {
		mutex_lock(&ec->lock);
		if (!ec->activated)
			ret = fan_ec_activate(ec);
		mutex_unlock(&ec->lock);
		if (ret)
			return ret;
	}
	ret = fan_table_write(ec, table);
	if (ret)
		goto rollback;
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
	fan_restore_table(ec, previous);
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
	case 'A':
		ret = fan_apply_staged(ec);
		return ret ? ret : count;
	case 'P':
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
		break;
	}
	return NOTIFY_OK;
}

static struct notifier_block inou_pm = {
	.notifier_call = inou_sleep_event,
};

static struct attribute *inou_attrs[] = {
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
	fan_guard_init(&ec->guard, &inou_fan_ops, ec, FAN_TIMEOUT_MS);
	platform_set_drvdata(pdev, ec);
	WRITE_ONCE(inou_ec, ec);
	return 0;
}

static void inou_remove(struct platform_device *pdev)
{
	struct inou *ec = platform_get_drvdata(pdev);
	int ret;

	if (!ec)
		return;
	if (READ_ONCE(inou_ec) == ec) {
		ret = fan_stop(&ec->guard, false);
		if (ret)
			dev_warn(ec->dev, "fan restore on remove failed: %d\n", ret);
		cancel_delayed_work_sync(&ec->guard.watchdog);
		unregister_pm_notifier(&inou_pm);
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

static int __init inou_init(void)
{
	int ret;

	ret = misc_register(&fan_misc);
	if (ret)
		return ret;
	ret = platform_driver_register(&inou_driver);
	if (ret)
		misc_deregister(&fan_misc);
	return ret;
}

static void __exit inou_exit(void)
{
	platform_driver_unregister(&inou_driver);
	misc_deregister(&fan_misc);
}

module_init(inou_init);
module_exit(inou_exit);
MODULE_LICENSE("GPL");
MODULE_DESCRIPTION("Read-only Mechrevo INOU cooling diagnostics");
