// SPDX-License-Identifier: GPL-2.0-only
/*
 * Panasonic CF-SV1 EC telemetry and controlled-write driver.
 *
 * Default locked mode (allow_writes=0): read-only M1 ABI, no writable sysfs
 * attributes, no EC write path reachable. Unlocked mode (allow_writes=1):
 * managed-write ABI with firmware handback on errors/exit. No M3 watchdog,
 * no background work, no write outside the named AML operations.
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
#include <linux/moduleparam.h>
#include <linux/mutex.h>
#include <linux/sysfs.h>
#include <linux/types.h>

#include "panasonic-ec-core.h"

#define PANASONIC_EC_ACPI_PATH "\\_SB.PC00.LPCB.EC0"
#define PANASONIC_EC_FSL_PATH "\\_SB.PC00.LPCB.EC0.TFN1._FSL"
#define PANASONIC_EC_NAME "panasonic_ec"
#define PANASONIC_EC_TEMP_COUNT 5

static int panasonic_ec_allow_writes = 0;
module_param_named(allow_writes, panasonic_ec_allow_writes, int, 0444);
MODULE_PARM_DESC(allow_writes,
		 "Enable managed write ABI (0=read-only default, 1=allow writes)");

static acpi_handle panasonic_ec_handle;
static acpi_handle panasonic_ec_fsl_handle;
static struct device *panasonic_ec_root;
static struct device *panasonic_ec_hwmon;
static struct panasonic_ec_state panasonic_ec_state;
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

/* Execute one whitelisted AML operation under panasonic_ec_lock. */
static int panasonic_ec_exec_op(const struct panasonic_ec_op *op, void *ctx)
{
	struct acpi_object_list args;
	union acpi_object argv[4];
	acpi_status status;
	unsigned long long value = 0;

	(void)ctx;
	switch (op->kind) {
	case PANASONIC_EC_OP_FSL:
		if (!panasonic_ec_fsl_handle)
			return -EIO;
		argv[0].type = ACPI_TYPE_INTEGER;
		argv[0].integer.value = (u64)op->arg;
		args.count = 1;
		args.pointer = &argv[0];
		status = acpi_evaluate_integer(panasonic_ec_fsl_handle, NULL,
					       &args, &value);
		break;
	case PANASONIC_EC_OP_SEFM:
	case PANASONIC_EC_OP_SEPL:
		if (!panasonic_ec_handle)
			return -EIO;
		argv[0].type = ACPI_TYPE_INTEGER;
		argv[0].integer.value = (u64)op->arg;
		args.count = 1;
		args.pointer = &argv[0];
		status = acpi_evaluate_integer(
			panasonic_ec_handle,
			op->kind == PANASONIC_EC_OP_SEFM ? "SEFM" : "SEPL",
			&args, &value);
		break;
	case PANASONIC_EC_OP_EC88:
		if (!panasonic_ec_handle)
			return -EIO;
		if (op->arg != PANASONIC_EC_EC88_CMD_B5)
			return -EIO;
		argv[0].type = ACPI_TYPE_INTEGER;
		argv[0].integer.value = (u64)op->arg;
		argv[1].type = ACPI_TYPE_INTEGER;
		argv[1].integer.value = (u64)op->reg;
		argv[2].type = ACPI_TYPE_INTEGER;
		argv[2].integer.value = (u64)op->lo;
		argv[3].type = ACPI_TYPE_INTEGER;
		argv[3].integer.value = (u64)op->hi;
		args.count = 4;
		args.pointer = argv;
		status = acpi_evaluate_integer(panasonic_ec_handle, "EC88",
					       &args, &value);
		if (ACPI_SUCCESS(status) &&
		    value == PANASONIC_EC_EC88_ERR)
			return -EIO;
		break;
	default:
		return -EIO;
	}
	if (ACPI_FAILURE(status))
		return -EIO;
	if (value == PANASONIC_EC_AML_ERR_SENTINEL)
		return -EIO;
	return 0;
}

typedef int (*panasonic_ec_store_fn)(struct panasonic_ec_state *st,
				     int allow_writes, const char *buf,
				     unsigned long len,
				     panasonic_ec_exec_fn exec, void *ctx,
				     unsigned long *errors);

static ssize_t panasonic_ec_do_store(const char *buf, size_t count,
				     panasonic_ec_store_fn fn)
{
	unsigned long errors = 0;
	int ret;

	mutex_lock(&panasonic_ec_lock);
	ret = fn(&panasonic_ec_state, panasonic_ec_allow_writes == 1,
		 buf, (unsigned long)count, panasonic_ec_exec_op, NULL,
		 &errors);
	mutex_unlock(&panasonic_ec_lock);
	if (errors)
		atomic64_add(errors, &panasonic_ec_acpi_errors);
	if (ret)
		return ret;
	return count;
}

static ssize_t panasonic_ownership_show(struct device *dev,
					struct device_attribute *attr,
					char *buf)
{
	int ownership;

	(void)dev;
	(void)attr;
	mutex_lock(&panasonic_ec_lock);
	ownership = panasonic_ec_state.ownership;
	mutex_unlock(&panasonic_ec_lock);
	return sysfs_emit(buf, "%s\n",
			  ownership == PANASONIC_EC_OWNER_MANAGED ?
			  "managed" : "firmware");
}

static ssize_t panasonic_ownership_store(struct device *dev,
					 struct device_attribute *attr,
					 const char *buf, size_t count)
{
	(void)dev;
	(void)attr;
	return panasonic_ec_do_store(buf, count,
				     panasonic_ec_write_ownership);
}

static ssize_t pwm1_show(struct device *dev, struct device_attribute *attr,
			 char *buf)
{
	int pct;

	(void)dev;
	(void)attr;
	mutex_lock(&panasonic_ec_lock);
	pct = panasonic_ec_state.override_pct;
	mutex_unlock(&panasonic_ec_lock);
	return sysfs_emit(buf, "%d\n", pct);
}

static ssize_t pwm1_store(struct device *dev, struct device_attribute *attr,
			  const char *buf, size_t count)
{
	(void)dev;
	(void)attr;
	return panasonic_ec_do_store(buf, count, panasonic_ec_write_pwm);
}

static ssize_t pwm1_enable_show(struct device *dev,
				struct device_attribute *attr, char *buf)
{
	int mode;

	(void)dev;
	(void)attr;
	mutex_lock(&panasonic_ec_lock);
	mode = panasonic_ec_state.pwm_mode;
	mutex_unlock(&panasonic_ec_lock);
	return sysfs_emit(buf, "%d\n", mode);
}

static ssize_t pwm1_enable_store(struct device *dev,
				 struct device_attribute *attr,
				 const char *buf, size_t count)
{
	(void)dev;
	(void)attr;
	return panasonic_ec_do_store(buf, count,
				     panasonic_ec_write_pwm_enable);
}

static ssize_t power1_cap_show(struct device *dev,
			       struct device_attribute *attr, char *buf)
{
	int watts;

	(void)dev;
	(void)attr;
	mutex_lock(&panasonic_ec_lock);
	watts = panasonic_ec_state.last_pl_w;
	mutex_unlock(&panasonic_ec_lock);
	return sysfs_emit(buf, "%llu\n",
			  (unsigned long long)watts * 1000000ULL);
}

static ssize_t power1_cap_store(struct device *dev,
				struct device_attribute *attr,
				const char *buf, size_t count)
{
	(void)dev;
	(void)attr;
	return panasonic_ec_do_store(buf, count,
				     panasonic_ec_write_power_cap);
}

static ssize_t power1_cap_min_show(struct device *dev,
				   struct device_attribute *attr, char *buf)
{
	(void)dev;
	(void)attr;
	return sysfs_emit(buf, "%llu\n", PANASONIC_EC_PL_MIN_UW);
}

static ssize_t power1_cap_max_show(struct device *dev,
				   struct device_attribute *attr, char *buf)
{
	(void)dev;
	(void)attr;
	return sysfs_emit(buf, "%llu\n", PANASONIC_EC_PL_MAX_UW);
}

static ssize_t panasonic_curve_show(struct device *dev,
				    struct device_attribute *attr, char *buf)
{
	int curve;

	(void)dev;
	(void)attr;
	mutex_lock(&panasonic_ec_lock);
	curve = panasonic_ec_state.curve;
	mutex_unlock(&panasonic_ec_lock);
	return sysfs_emit(buf, "%s\n",
			  curve == PANASONIC_EC_CURVE_QUIET ? "quiet" : "cool");
}

static ssize_t panasonic_curve_store(struct device *dev,
				     struct device_attribute *attr,
				     const char *buf, size_t count)
{
	(void)dev;
	(void)attr;
	return panasonic_ec_do_store(buf, count, panasonic_ec_write_curve);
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

static struct device_attribute panasonic_ec_ownership_ro =
	__ATTR(panasonic_ownership, 0444, panasonic_ownership_show, NULL);
static DEVICE_ATTR(panasonic_ownership, 0664, panasonic_ownership_show,
		   panasonic_ownership_store);
static DEVICE_ATTR(pwm1, 0664, pwm1_show, pwm1_store);
static DEVICE_ATTR(pwm1_enable, 0664, pwm1_enable_show, pwm1_enable_store);
static DEVICE_ATTR(power1_cap, 0664, power1_cap_show, power1_cap_store);
static DEVICE_ATTR_RO(power1_cap_min);
static DEVICE_ATTR_RO(power1_cap_max);
static DEVICE_ATTR(panasonic_curve, 0664, panasonic_curve_show,
		   panasonic_curve_store);
static DEVICE_ATTR_RO(panasonic_cefm);
static DEVICE_ATTR_RO(panasonic_eple);
static DEVICE_ATTR_RO(panasonic_pen1);
static DEVICE_ATTR_RO(panasonic_pen2);
static DEVICE_ATTR_RO(panasonic_errors);

static struct attribute *panasonic_ec_attrs_locked[] = {
	&panasonic_ec_ownership_ro.attr,
	&dev_attr_panasonic_cefm.attr,
	&dev_attr_panasonic_eple.attr,
	&dev_attr_panasonic_pen1.attr,
	&dev_attr_panasonic_pen2.attr,
	&dev_attr_panasonic_errors.attr,
	NULL
};

static struct attribute *panasonic_ec_attrs_writable[] = {
	&dev_attr_panasonic_ownership.attr,
	&dev_attr_pwm1.attr,
	&dev_attr_pwm1_enable.attr,
	&dev_attr_power1_cap.attr,
	&dev_attr_power1_cap_min.attr,
	&dev_attr_power1_cap_max.attr,
	&dev_attr_panasonic_curve.attr,
	&dev_attr_panasonic_cefm.attr,
	&dev_attr_panasonic_eple.attr,
	&dev_attr_panasonic_pen1.attr,
	&dev_attr_panasonic_pen2.attr,
	&dev_attr_panasonic_errors.attr,
	NULL
};

static const struct attribute_group panasonic_ec_group_locked = {
	.attrs = panasonic_ec_attrs_locked,
};

static const struct attribute_group panasonic_ec_group_writable = {
	.attrs = panasonic_ec_attrs_writable,
};

static const struct attribute_group *panasonic_ec_groups_locked[] = {
	&panasonic_ec_group_locked,
	NULL
};

static const struct attribute_group *panasonic_ec_groups_writable[] = {
	&panasonic_ec_group_writable,
	NULL
};

static int __init panasonic_ec_init(void)
{
	const char *dmi_name;
	const struct attribute_group **groups;
	acpi_status status;
	int ret;

	if (panasonic_ec_allow_writes != 0 && panasonic_ec_allow_writes != 1)
		return -EINVAL;

	dmi_name = dmi_get_system_info(DMI_PRODUCT_NAME);
	if (!panasonic_ec_dmi_allowed(dmi_name))
		return -ENODEV;

	status = acpi_get_handle(NULL, PANASONIC_EC_ACPI_PATH,
				 &panasonic_ec_handle);
	if (ACPI_FAILURE(status) || !panasonic_ec_handle)
		return -ENODEV;

	if (panasonic_ec_allow_writes == 1) {
		status = acpi_get_handle(NULL, PANASONIC_EC_FSL_PATH,
					 &panasonic_ec_fsl_handle);
		if (ACPI_FAILURE(status) || !panasonic_ec_fsl_handle) {
			panasonic_ec_handle = NULL;
			return -ENODEV;
		}
	}

	panasonic_ec_state_init(&panasonic_ec_state);

	panasonic_ec_root = root_device_register(PANASONIC_EC_NAME);
	if (IS_ERR(panasonic_ec_root)) {
		ret = PTR_ERR(panasonic_ec_root);
		panasonic_ec_root = NULL;
		panasonic_ec_handle = NULL;
		panasonic_ec_fsl_handle = NULL;
		return ret;
	}

	groups = panasonic_ec_allow_writes == 1 ?
		 panasonic_ec_groups_writable : panasonic_ec_groups_locked;
	panasonic_ec_hwmon = hwmon_device_register_with_info(
		panasonic_ec_root, PANASONIC_EC_NAME, NULL,
		&panasonic_ec_chip_info, groups);
	if (IS_ERR(panasonic_ec_hwmon)) {
		ret = PTR_ERR(panasonic_ec_hwmon);
		panasonic_ec_hwmon = NULL;
		root_device_unregister(panasonic_ec_root);
		panasonic_ec_root = NULL;
		panasonic_ec_handle = NULL;
		panasonic_ec_fsl_handle = NULL;
		return ret;
	}
	return 0;
}

static void __exit panasonic_ec_exit(void)
{
	unsigned long errors = 0;

	if (!IS_ERR_OR_NULL(panasonic_ec_hwmon)) {
		hwmon_device_unregister(panasonic_ec_hwmon);
		panasonic_ec_hwmon = NULL;
	}
	if (!IS_ERR_OR_NULL(panasonic_ec_root)) {
		root_device_unregister(panasonic_ec_root);
		panasonic_ec_root = NULL;
	}
	if (panasonic_ec_allow_writes == 1) {
		mutex_lock(&panasonic_ec_lock);
		panasonic_ec_exit_handback(&panasonic_ec_state, 1,
					   panasonic_ec_exec_op, NULL,
					   &errors);
		mutex_unlock(&panasonic_ec_lock);
		if (errors)
			atomic64_add(errors, &panasonic_ec_acpi_errors);
	}
	panasonic_ec_handle = NULL;
	panasonic_ec_fsl_handle = NULL;
}

module_init(panasonic_ec_init);
module_exit(panasonic_ec_exit);

MODULE_LICENSE("GPL");
MODULE_AUTHOR("sv-next");
MODULE_DESCRIPTION("Read-only Panasonic CF-SV1 EC telemetry and controlled writes");
