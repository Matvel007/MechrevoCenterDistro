// SPDX-License-Identifier: GPL-2.0-only
// VM-only FAN_V3 writer fixture. It never accesses physical EC or MMIO.
#include <linux/miscdevice.h>
#include <linux/module.h>
#include <linux/mutex.h>

#define TABLE_SIZE 0x60

static DEFINE_MUTEX(lock);
static u8 active[TABLE_SIZE];
static u8 staged[TABLE_SIZE];
static u8 previous[TABLE_SIZE];
static int fault;
static char state[16] = "idle";

static int controller_write(size_t offset, u8 value)
{
	if (fault == 2 && offset == 91)
		return -ENODEV;
	active[offset] = value;
	return 0;
}

static int controller_read(size_t offset, u8 *value)
{
	if (fault == 1 && offset == 37) {
		*value = active[offset] ^ 0x40;
		return 0;
	}
	*value = active[offset];
	return 0;
}

static ssize_t staged_read(struct file *file, struct kobject *kobj,
			   const struct bin_attribute *attr, char *buffer,
			   loff_t offset, size_t count)
{
	ssize_t copied;

	if (offset < 0 || offset >= TABLE_SIZE)
		return 0;
	copied = min_t(size_t, count, TABLE_SIZE - offset);
	mutex_lock(&lock);
	memcpy(buffer, staged + offset, copied);
	mutex_unlock(&lock);
	return copied;
}

static ssize_t staged_write(struct file *file, struct kobject *kobj,
			    const struct bin_attribute *attr, char *buffer,
			    loff_t offset, size_t count)
{
	if (offset < 0 || offset + count > TABLE_SIZE)
		return -EINVAL;
	mutex_lock(&lock);
	memcpy(staged + offset, buffer, count);
	strscpy(state, "staged", sizeof(state));
	mutex_unlock(&lock);
	return count;
}

static ssize_t active_read(struct file *file, struct kobject *kobj,
			   const struct bin_attribute *attr, char *buffer,
			   loff_t offset, size_t count)
{
	ssize_t copied;

	if (offset < 0 || offset >= TABLE_SIZE)
		return 0;
	copied = min_t(size_t, count, TABLE_SIZE - offset);
	mutex_lock(&lock);
	memcpy(buffer, active + offset, copied);
	mutex_unlock(&lock);
	return copied;
}

static ssize_t commit_show(struct device *dev, struct device_attribute *attr,
			   char *buffer)
{
	return sysfs_emit(buffer, "%s\n", state);
}

static ssize_t commit_store(struct device *dev, struct device_attribute *attr,
			    const char *buffer, size_t count)
{
	u8 value;
	size_t i;
	int ret = 0;

	if (count < 1 || buffer[0] != '1')
		return -EINVAL;
	mutex_lock(&lock);
	memcpy(previous, active, sizeof(active));
	strscpy(state, "writing", sizeof(state));
	for (i = 0; i < TABLE_SIZE; i++) {
		ret = controller_write(i, staged[i]);
		if (ret)
			break;
		ret = controller_read(i, &value);
		if (ret || value != staged[i]) {
			ret = ret ?: -EIO;
			break;
		}
	}
	if (ret) {
		memcpy(active, previous, sizeof(active));
		strscpy(state, "rollback", sizeof(state));
		mutex_unlock(&lock);
		return ret;
	}
	strscpy(state, "committed", sizeof(state));
	mutex_unlock(&lock);
	return count;
}

static ssize_t fault_show(struct device *dev, struct device_attribute *attr,
			  char *buffer)
{
	return sysfs_emit(buffer, "%d\n", fault);
}

static ssize_t fault_store(struct device *dev, struct device_attribute *attr,
			   const char *buffer, size_t count)
{
	return kstrtoint(buffer, 10, &fault) ? -EINVAL : count;
}

static ssize_t status_show(struct device *dev, struct device_attribute *attr,
			   char *buffer)
{
	ssize_t result;

	mutex_lock(&lock);
	result = sysfs_emit(buffer, "%s\n", state);
	mutex_unlock(&lock);
	return result;
}

static DEVICE_ATTR_RW(commit);
static DEVICE_ATTR_RW(fault);
static DEVICE_ATTR_RO(status);

static struct bin_attribute staged_attr = {
	.attr = { .name = "staged", .mode = 0600 },
	.size = TABLE_SIZE,
	.read = staged_read,
	.write = staged_write,
};
static struct bin_attribute active_attr = {
	.attr = { .name = "active", .mode = 0400 },
	.size = TABLE_SIZE,
	.read = active_read,
};
static struct attribute *writer_attrs[] = {
	&dev_attr_commit.attr, &dev_attr_fault.attr, &dev_attr_status.attr, NULL,
};
static const struct bin_attribute *writer_bin_attrs[] = {
	&staged_attr, &active_attr, NULL,
};
static const struct attribute_group writer_group = {
	.attrs = writer_attrs,
	.bin_attrs = writer_bin_attrs,
};
static const struct attribute_group *writer_groups[] = { &writer_group, NULL };
static struct miscdevice writer = {
	.minor = MISC_DYNAMIC_MINOR,
	.name = "inou-fan-write",
	.mode = 0600,
	.groups = writer_groups,
};

static int __init writer_init(void)
{
	size_t i;

	for (i = 0; i < TABLE_SIZE; i++)
		active[i] = i ^ 0x5a;
	memcpy(staged, active, sizeof(active));
	return misc_register(&writer);
}

static void __exit writer_exit(void)
{
	misc_deregister(&writer);
}

module_init(writer_init);
module_exit(writer_exit);
MODULE_LICENSE("GPL");
MODULE_DESCRIPTION("In-memory FAN_V3 staging/readback/rollback fixture");
