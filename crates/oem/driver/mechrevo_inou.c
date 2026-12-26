// SPDX-License-Identifier: GPL-2.0-only
// Diagnostic transport only. No raw address interface, EC writes or autoload.
#include <linux/acpi.h>
#include <linux/delay.h>
#include <linux/ioport.h>
#include <linux/module.h>
#include <linux/platform_device.h>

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
	MODE = 0x751,
	PWM1 = 0x75b,
	PWM2 = 0x75c,
	FAN_VERSION = 0x782,
	FAN_CTRL = 0x78e,
	SPLIT = 0x7c5,
	ENABLE = 0x7c6,
};

struct inou {
	struct mutex lock;
	struct resource *mem;
};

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

static struct attribute *inou_attrs[] = {
	&dev_attr_mode_byte.attr, &dev_attr_pwm1_raw.attr, &dev_attr_pwm2_raw.attr,
	&dev_attr_gpu_temp.attr, &dev_attr_fan_ctrl.attr, &dev_attr_fan_split.attr,
	&dev_attr_fan_enable.attr, &dev_attr_fan_version.attr,
	&dev_attr_tach_sample.attr, NULL,
};
ATTRIBUTE_GROUPS(inou);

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
	ec = devm_kzalloc(dev, sizeof(*ec), GFP_KERNEL);
	if (!ec)
		return -ENOMEM;
	if (!request_mem_region_exclusive(mem->start, resource_size(mem),
					  dev_driver_string(dev)))
		return -EBUSY;
	ret = devm_add_action_or_reset(dev, release_mem, mem);
	if (ret)
		return ret;
	ec->mem = mem;
	mutex_init(&ec->lock);
	platform_set_drvdata(pdev, ec);
	return 0;
}

static const struct acpi_device_id inou_ids[] = {
	{ "INOU0000" }, {}
};

static struct platform_driver inou_driver = {
	.probe = inou_probe,
	.driver = {
		.name = "mechrevo-inou",
		.acpi_match_table = inou_ids,
		.dev_groups = inou_groups,
	},
};
module_platform_driver(inou_driver);
MODULE_LICENSE("GPL");
MODULE_DESCRIPTION("Read-only Mechrevo INOU cooling diagnostics");
