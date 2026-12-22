// SPDX-License-Identifier: GPL-2.0-only
/*
 * Read-only Panasonic CF-SV1 EC telemetry driver.
 *
 * M1 scope: DMI allowlist + ACPI namespace lookup + read-only hwmon/vendor
 * attributes. Only the read-only path exists in this module.
 */
#include <linux/acpi.h>
#include <linux/atomic.h>
#include <linux/device.h>
#include <linux/dmi.h>
#include <linux/err.h>
#include <linux/errno.h>
#include <linux/hwmon.h>
#include <linux/init.h>
#include <linux/kernel.h>
#include <linux/module.h>
#include <linux/mutex.h>
#include <linux/sysfs.h>
#include <linux/types.h>

#include "panasonic-ec-core.h"

#define PANASONIC_EC_ACPI_PATH "\\_SB.PC00.LPCB.EC0"
#define PANASONIC_EC_NAME "panasonic_ec"
#define PANASONIC_EC_TEMP_COUNT 5

static acpi_handle panasonic_ec_handle;
static struct device *panasonic_ec_root;
static struct device *panasonic_ec_hwmon;
static DEFINE_MUTEX(panasonic_ec_lock);
static atomic64_t panasonic_ec_acpi_errors = ATOMIC64_INIT(0);
static atomic64_t panasonic_ec_invalid_temp = ATOMIC64_INIT(0);

static const u8 panasonic_ec_temp_regs[PANASONIC_EC_TEMP_COUNT] = {
	0x66, 0x60, 0x61, 0x70, 0xA1
};

static const char *const panasonic_ec_temp_labels[PANASONIC_EC_TEMP_COUNT] = {
	"memory", "skin1", "skin2", "vr", "charger1"
};

static int panasonic_ec_read_ec50(u8 reg, unsigned long long *raw)
{
	struct acpi_object_list args;
	union acpi_object arg;
	acpi_status status;

	arg.type = ACPI_TYPE_INTEGER;
	arg.integer.value = reg;
	args.count = 1;
	args.pointer = &arg;

	mutex_lock(&panasonic_ec_lock);
	status = acpi_evaluate_integer(panasonic_ec_handle, "EC50", &args, raw);
	mutex_unlock(&panasonic_ec_lock);

	if (ACPI_FAILURE(status)) {
		atomic64_inc(&panasonic_ec_acpi_errors);
		return -EIO;
	}
	return 0;
}

static int panasonic_ec_read_named(acpi_string name, unsigned long long *value)
{
	acpi_status status;

	mutex_lock(&panasonic_ec_lock);
	status = acpi_evaluate_integer(panasonic_ec_handle, name, NULL, value);
	mutex_unlock(&panasonic_ec_lock);

	if (ACPI_FAILURE(status)) {
		atomic64_inc(&panasonic_ec_acpi_errors);
		return -EIO;
	}
	return 0;
}

static int panasonic_ec_read_temp(int channel, long *val)
{
	unsigned long long raw = 0;
	int ret;

	if (channel < 0 || channel >= PANASONIC_EC_TEMP_COUNT)
		return -EINVAL;

	ret = panasonic_ec_read_ec50(panasonic_ec_temp_regs[channel], &raw);
	if (ret)
		return ret;

	if (panasonic_ec_decode_ec50(raw, val) != 0) {
		atomic64_inc(&panasonic_ec_invalid_temp);
		return -EIO;
	}
	return 0;
}

static int panasonic_ec_hwmon_read(struct device *dev,
				   enum hwmon_sensor_types type,
				   u32 attr, int channel, long *val)
{
	(void)dev;
	if (type != hwmon_temp || attr != hwmon_temp_input)
		return -EOPNOTSUPP;
	return panasonic_ec_read_temp(channel, val);
}

static int panasonic_ec_hwmon_read_string(struct device *dev,
					  enum hwmon_sensor_types type,
					  u32 attr, int channel,
					  const char **str)
{
	(void)dev;
	if (type != hwmon_temp || attr != hwmon_temp_label ||
	    channel < 0 || channel >= PANASONIC_EC_TEMP_COUNT)
		return -EOPNOTSUPP;
	*str = panasonic_ec_temp_labels[channel];
	return 0;
}

static umode_t panasonic_ec_hwmon_is_visible(const void *drvdata,
					     enum hwmon_sensor_types type,
					     u32 attr, int channel)
{
	(void)drvdata;
	if (type != hwmon_temp)
		return 0;
	if (channel < 0 || channel >= PANASONIC_EC_TEMP_COUNT)
		return 0;
	if (attr == hwmon_temp_input || attr == hwmon_temp_label)
		return 0444;
	return 0;
}

static const struct hwmon_ops panasonic_ec_hwmon_ops = {
	.is_visible = panasonic_ec_hwmon_is_visible,
	.read = panasonic_ec_hwmon_read,
	.read_string = panasonic_ec_hwmon_read_string,
};

static const struct hwmon_channel_info *const panasonic_ec_hwmon_info[] = {
	HWMON_CHANNEL_INFO(temp,
			   HWMON_T_INPUT | HWMON_T_LABEL,
			   HWMON_T_INPUT | HWMON_T_LABEL,
			   HWMON_T_INPUT | HWMON_T_LABEL,
			   HWMON_T_INPUT | HWMON_T_LABEL,
			   HWMON_T_INPUT | HWMON_T_LABEL),
	NULL
};

static const struct hwmon_chip_info panasonic_ec_chip_info = {
	.ops = &panasonic_ec_hwmon_ops,
	.info = panasonic_ec_hwmon_info,
};

static ssize_t panasonic_ownership_show(struct device *dev,
					struct device_attribute *attr,
					char *buf)
{
	(void)dev;
	(void)attr;
	return sysfs_emit(buf, "firmware\n");
}

static ssize_t panasonic_cefm_show(struct device *dev,
				   struct device_attribute *attr, char *buf)
{
	unsigned long long value = 0;
	int ret;

	(void)dev;
	(void)attr;
	ret = panasonic_ec_read_named("CEFM", &value);
	if (ret)
		return ret;
	return sysfs_emit(buf, "0x%llx\n", value);
}

static ssize_t panasonic_eple_show(struct device *dev,
				   struct device_attribute *attr, char *buf)
{
	unsigned long long value = 0;
	int ret;

	(void)dev;
	(void)attr;
	ret = panasonic_ec_read_named("EPLE", &value);
	if (ret)
		return ret;
	return sysfs_emit(buf, "0x%llx\n", value);
}

static ssize_t panasonic_pen1_show(struct device *dev,
				   struct device_attribute *attr, char *buf)
{
	unsigned long long value = 0;
	int ret;

	(void)dev;
	(void)attr;
	ret = panasonic_ec_read_named("PEN1", &value);
	if (ret)
		return ret;
	return sysfs_emit(buf, "0x%llx\n", value);
}

static ssize_t panasonic_pen2_show(struct device *dev,
				   struct device_attribute *attr, char *buf)
{
	unsigned long long value = 0;
	int ret;

	(void)dev;
	(void)attr;
	ret = panasonic_ec_read_named("PEN2", &value);
	if (ret)
		return ret;
	return sysfs_emit(buf, "0x%llx\n", value);
}

static ssize_t panasonic_errors_show(struct device *dev,
				     struct device_attribute *attr,
				     char *buf)
{
	unsigned long long acpi_errors;
	unsigned long long invalid_temp;

	(void)dev;
	(void)attr;
	acpi_errors = (unsigned long long)atomic64_read(&panasonic_ec_acpi_errors);
	invalid_temp = (unsigned long long)atomic64_read(&panasonic_ec_invalid_temp);
	return sysfs_emit(buf, "acpi_errors=%llu\ninvalid_temp=%llu\n",
			 acpi_errors, invalid_temp);
}

static DEVICE_ATTR_RO(panasonic_ownership);
static DEVICE_ATTR_RO(panasonic_cefm);
static DEVICE_ATTR_RO(panasonic_eple);
static DEVICE_ATTR_RO(panasonic_pen1);
static DEVICE_ATTR_RO(panasonic_pen2);
static DEVICE_ATTR_RO(panasonic_errors);

static struct attribute *panasonic_ec_attrs[] = {
	&dev_attr_panasonic_ownership.attr,
	&dev_attr_panasonic_cefm.attr,
	&dev_attr_panasonic_eple.attr,
	&dev_attr_panasonic_pen1.attr,
	&dev_attr_panasonic_pen2.attr,
	&dev_attr_panasonic_errors.attr,
	NULL
};

static const struct attribute_group panasonic_ec_attr_group = {
	.attrs = panasonic_ec_attrs,
};

static const struct attribute_group *panasonic_ec_groups[] = {
	&panasonic_ec_attr_group,
	NULL
};

static int __init panasonic_ec_init(void)
{
	const char *dmi_name;
	acpi_status status;
	int ret;

	dmi_name = dmi_get_system_info(DMI_PRODUCT_NAME);
	if (!panasonic_ec_dmi_allowed(dmi_name))
		return -ENODEV;

	status = acpi_get_handle(NULL, PANASONIC_EC_ACPI_PATH,
				 &panasonic_ec_handle);
	if (ACPI_FAILURE(status) || !panasonic_ec_handle)
		return -ENODEV;

	panasonic_ec_root = root_device_register(PANASONIC_EC_NAME);
	if (IS_ERR(panasonic_ec_root)) {
		ret = PTR_ERR(panasonic_ec_root);
		panasonic_ec_root = NULL;
		panasonic_ec_handle = NULL;
		return ret;
	}

	panasonic_ec_hwmon = hwmon_device_register_with_info(
		panasonic_ec_root, PANASONIC_EC_NAME, NULL,
		&panasonic_ec_chip_info, panasonic_ec_groups);
	if (IS_ERR(panasonic_ec_hwmon)) {
		ret = PTR_ERR(panasonic_ec_hwmon);
		panasonic_ec_hwmon = NULL;
		root_device_unregister(panasonic_ec_root);
		panasonic_ec_root = NULL;
		panasonic_ec_handle = NULL;
		return ret;
	}
	return 0;
}

static void __exit panasonic_ec_exit(void)
{
	if (!IS_ERR_OR_NULL(panasonic_ec_hwmon)) {
		hwmon_device_unregister(panasonic_ec_hwmon);
		panasonic_ec_hwmon = NULL;
	}
	if (!IS_ERR_OR_NULL(panasonic_ec_root)) {
		root_device_unregister(panasonic_ec_root);
		panasonic_ec_root = NULL;
	}
	panasonic_ec_handle = NULL;
}

module_init(panasonic_ec_init);
module_exit(panasonic_ec_exit);

MODULE_LICENSE("GPL");
MODULE_AUTHOR("sv-next");
MODULE_DESCRIPTION("Read-only Panasonic CF-SV1 EC telemetry");
