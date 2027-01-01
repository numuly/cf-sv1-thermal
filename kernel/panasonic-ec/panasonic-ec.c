// SPDX-License-Identifier: GPL-2.0-only
/*
 * Panasonic CF-SV1 EC telemetry and managed-write driver (M3 safety hardening).
 * Write ABI is always exposed; default ownership stays FIRMWARE (zero EC
 * writes until explicit managed takeover). Watchdog/thermal/PM handback.
 */
#include <linux/acpi.h>
#include <linux/atomic.h>
#include <linux/device.h>
#include <linux/dmi.h>
#include <linux/err.h>
#include <linux/errno.h>
#include <linux/hwmon.h>
#include <linux/init.h>
#include <linux/jiffies.h>
#include <linux/kernel.h>
#include <linux/module.h>
#include <linux/moduleparam.h>
#include <linux/mutex.h>
#include <linux/notifier.h>
#include <linux/reboot.h>
#include <linux/suspend.h>
#include <linux/sysfs.h>
#include <linux/thermal.h>
#include <linux/types.h>
#include <linux/workqueue.h>
#include "panasonic-ec-core.h"
#define PANASONIC_EC_ACPI_PATH "\\_SB.PC00.LPCB.EC0"
#define PANASONIC_EC_FSL_PATH "\\_SB.PC00.LPCB.EC0.TFN1._FSL"
#define PANASONIC_EC_NAME "panasonic_ec"
#define PANASONIC_EC_TEMP_COUNT 5

static int panasonic_ec_heartbeat_timeout = PANASONIC_EC_HEARTBEAT_DEFAULT_S;
module_param_named(heartbeat_timeout, panasonic_ec_heartbeat_timeout, int, 0444);
MODULE_PARM_DESC(heartbeat_timeout,
		 "Heartbeat timeout seconds (5-30, default 15)");

static acpi_handle panasonic_ec_handle;
static acpi_handle panasonic_ec_fsl_handle;
static struct device *panasonic_ec_root;
static struct device *panasonic_ec_hwmon;
static struct panasonic_ec_state panasonic_ec_state;
static DEFINE_MUTEX(panasonic_ec_lock);
static atomic64_t panasonic_ec_acpi_errors = ATOMIC64_INIT(0);
static atomic64_t panasonic_ec_invalid_temp = ATOMIC64_INIT(0);
static struct delayed_work panasonic_ec_watchdog_work;
static struct delayed_work panasonic_ec_thermal_work;
static atomic_t panasonic_ec_exiting = ATOMIC_INIT(0);
static atomic_t panasonic_ec_paused = ATOMIC_INIT(0);
static bool panasonic_ec_pm_registered;
static bool panasonic_ec_reboot_registered;
static bool panasonic_ec_die_warned;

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

/* Cached EC50 snapshot: avoids repeated ACPI transactions for adjacent hwmon
 * reads while thermal work keeps doing real reads. Max age 1s matches the 1s
 * thermal cadence; stale/invalid entries fall back to a real EC50 read.
 */
#define PANASONIC_EC_TEMP_CACHE_MAX_AGE HZ

static struct {
	long mc[PANASONIC_EC_TEMP_COUNT];
	unsigned long ts[PANASONIC_EC_TEMP_COUNT];
	bool valid[PANASONIC_EC_TEMP_COUNT];
} panasonic_ec_temp_cache;

static int panasonic_ec_read_temp_live(int channel, long *val)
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
	mutex_lock(&panasonic_ec_lock);
	panasonic_ec_temp_cache.mc[channel] = *val;
	panasonic_ec_temp_cache.ts[channel] = jiffies;
	panasonic_ec_temp_cache.valid[channel] = true;
	mutex_unlock(&panasonic_ec_lock);
	return 0;
}

static int panasonic_ec_read_temp(int channel, long *val)
{
	if (channel < 0 || channel >= PANASONIC_EC_TEMP_COUNT)
		return -EINVAL;
	mutex_lock(&panasonic_ec_lock);
	if (panasonic_ec_temp_cache.valid[channel] &&
	    time_before(jiffies, panasonic_ec_temp_cache.ts[channel] +
				PANASONIC_EC_TEMP_CACHE_MAX_AGE)) {
		*val = panasonic_ec_temp_cache.mc[channel];
		mutex_unlock(&panasonic_ec_lock);
		return 0;
	}
	mutex_unlock(&panasonic_ec_lock);
	return panasonic_ec_read_temp_live(channel, val);
}

static int panasonic_ec_zone_temp(const char *name, long *mc)
{
	struct thermal_zone_device *tz;
	int temp;
	tz = thermal_zone_get_zone_by_name(name);
	if (IS_ERR_OR_NULL(tz) || thermal_zone_get_temp(tz, &temp))
		return -EIO;
	if (!panasonic_ec_die_temp_valid((long)temp))
		return -EIO;
	*mc = (long)temp;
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

static void panasonic_ec_watchdog_workfn(struct work_struct *work)
{
	unsigned long errors = 0;
	(void)work;
	if (atomic_read(&panasonic_ec_exiting))
		return;
	mutex_lock(&panasonic_ec_lock);
	panasonic_ec_handback_retry_step(&panasonic_ec_state,
					 panasonic_ec_exec_op, NULL, &errors);
	if (panasonic_ec_heartbeat_expired(&panasonic_ec_state, jiffies))
		panasonic_ec_watchdog_timeout_event(&panasonic_ec_state,
						    panasonic_ec_exec_op,
						    NULL, &errors);
	mutex_unlock(&panasonic_ec_lock);
	if (errors)
		atomic64_add(errors, &panasonic_ec_acpi_errors);
	if (!atomic_read(&panasonic_ec_exiting) && !atomic_read(&panasonic_ec_paused))
		schedule_delayed_work(&panasonic_ec_watchdog_work, HZ);
}

static void panasonic_ec_thermal_workfn(struct work_struct *work)
{
	long t, skin = 0, vr = 0, die = 0, z;
	int sv = 0, vv = 0, dv = 0;
	unsigned long errors = 0;
	(void)work;
	if (atomic_read(&panasonic_ec_exiting))
		return;
	/* Real EC reads (protection source); live reads refresh the cache snapshot. */
	if (!panasonic_ec_read_temp_live(1, &t)) {
		skin = t;
		sv = 1;
	}
	if (!panasonic_ec_read_temp_live(2, &t) && (!sv || t > skin)) {
		skin = t;
		sv = 1;
	}
	if (!panasonic_ec_read_temp_live(3, &t)) {
		vr = t;
		vv = 1;
	}
	if (!panasonic_ec_zone_temp("x86_pkg_temp", &z)) {
		die = z;
		dv = 1;
	}
	if (!panasonic_ec_zone_temp("TCPU", &z) && (!dv || z > die)) {
		die = z;
		dv = 1;
	}
	mutex_lock(&panasonic_ec_lock);
	if (!dv && !panasonic_ec_die_warned) {
		panasonic_ec_die_warned = true;
		pr_warn("panasonic_ec: die thermal source unavailable; using EC skin/VR\n");
	}
	panasonic_ec_state.die_degraded = dv ? 0 : 1;
	if (panasonic_ec_thermal_step(&panasonic_ec_state, sv, skin, vv, vr,
				      dv, die))
		panasonic_ec_thermal_trip(&panasonic_ec_state, panasonic_ec_exec_op,
					  NULL, &errors);
	mutex_unlock(&panasonic_ec_lock);
	if (errors)
		atomic64_add(errors, &panasonic_ec_acpi_errors);
	if (!atomic_read(&panasonic_ec_exiting) && !atomic_read(&panasonic_ec_paused))
		schedule_delayed_work(&panasonic_ec_thermal_work, HZ);
}

static int panasonic_ec_pm_notify(struct notifier_block *nb,
				  unsigned long action, void *data)
{
	unsigned long errors = 0;
	(void)nb;
	(void)data;
	if (action == PM_SUSPEND_PREPARE) {
		atomic_set(&panasonic_ec_paused, 1);
		cancel_delayed_work_sync(&panasonic_ec_watchdog_work);
		cancel_delayed_work_sync(&panasonic_ec_thermal_work);
		mutex_lock(&panasonic_ec_lock);
		panasonic_ec_suspend_enter(&panasonic_ec_state,
					   panasonic_ec_exec_op, NULL, &errors);
		mutex_unlock(&panasonic_ec_lock);
		if (errors)
			atomic64_add(errors, &panasonic_ec_acpi_errors);
	} else if (action == PM_POST_SUSPEND) {
		mutex_lock(&panasonic_ec_lock);
		panasonic_ec_resume_state(&panasonic_ec_state);
		mutex_unlock(&panasonic_ec_lock);
		atomic_set(&panasonic_ec_paused, 0);
		if (!atomic_read(&panasonic_ec_exiting)) {
			schedule_delayed_work(&panasonic_ec_watchdog_work, HZ);
			schedule_delayed_work(&panasonic_ec_thermal_work, HZ);
		}
	}
	return NOTIFY_DONE;
}

static int panasonic_ec_reboot_notify(struct notifier_block *nb,
				      unsigned long action, void *data)
{
	unsigned long errors = 0;
	(void)nb;
	(void)data;
	if (action != SYS_POWER_OFF && action != SYS_HALT && action != SYS_RESTART)
		return NOTIFY_DONE;
	atomic_set(&panasonic_ec_paused, 1);
	cancel_delayed_work_sync(&panasonic_ec_watchdog_work);
	cancel_delayed_work_sync(&panasonic_ec_thermal_work);
	mutex_lock(&panasonic_ec_lock);
	panasonic_ec_reboot_event(&panasonic_ec_state, panasonic_ec_exec_op,
				  NULL, &errors);
	mutex_unlock(&panasonic_ec_lock);
	if (errors)
		atomic64_add(errors, &panasonic_ec_acpi_errors);
	return NOTIFY_DONE;
}

static struct notifier_block panasonic_ec_pm_nb = {
	.notifier_call = panasonic_ec_pm_notify,
};
static struct notifier_block panasonic_ec_reboot_nb = {
	.notifier_call = panasonic_ec_reboot_notify,
};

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
	ret = fn(&panasonic_ec_state, 1, buf, (unsigned long)count,
		 panasonic_ec_exec_op, NULL, &errors);
	if (!ret && fn == panasonic_ec_write_ownership) {
		if (panasonic_ec_state.ownership == PANASONIC_EC_OWNER_MANAGED)
			panasonic_ec_heartbeat_touch(
				&panasonic_ec_state, jiffies,
				msecs_to_jiffies(panasonic_ec_heartbeat_timeout * 1000));
		else
			panasonic_ec_heartbeat_clear(&panasonic_ec_state);
	}
	mutex_unlock(&panasonic_ec_lock);
	if (errors)
		atomic64_add(errors, &panasonic_ec_acpi_errors);
	if (ret)
		return ret;
	return count;
}

static ssize_t panasonic_heartbeat_show(struct device *dev,
					struct device_attribute *attr, char *buf)
{
	int active;
	(void)dev;
	(void)attr;
	mutex_lock(&panasonic_ec_lock);
	active = panasonic_ec_state.ownership == PANASONIC_EC_OWNER_MANAGED;
	mutex_unlock(&panasonic_ec_lock);
	return sysfs_emit(buf, "%d\n", active);
}

static ssize_t panasonic_heartbeat_store(struct device *dev,
					 struct device_attribute *attr,
					 const char *buf, size_t count)
{
	int ret;
	(void)dev;
	(void)attr;
	mutex_lock(&panasonic_ec_lock);
	ret = panasonic_ec_write_heartbeat(
		&panasonic_ec_state, 1, buf, (unsigned long)count, jiffies,
		msecs_to_jiffies(panasonic_ec_heartbeat_timeout * 1000));
	mutex_unlock(&panasonic_ec_lock);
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
	watts = panasonic_ec_state.pl1_w;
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

static ssize_t panasonic_pl1_w_show(struct device *dev,
				    struct device_attribute *attr, char *buf)
{
	int watts;
	(void)dev;
	(void)attr;
	mutex_lock(&panasonic_ec_lock);
	watts = panasonic_ec_state.pl1_w;
	mutex_unlock(&panasonic_ec_lock);
	return sysfs_emit(buf, "%d\n", watts);
}

static ssize_t panasonic_pl1_w_store(struct device *dev,
				     struct device_attribute *attr,
				     const char *buf, size_t count)
{
	(void)dev;
	(void)attr;
	return panasonic_ec_do_store(buf, count, panasonic_ec_write_pl1);
}

static ssize_t panasonic_pl2_w_show(struct device *dev,
				    struct device_attribute *attr, char *buf)
{
	int watts;
	(void)dev;
	(void)attr;
	mutex_lock(&panasonic_ec_lock);
	watts = panasonic_ec_state.pl2_w;
	mutex_unlock(&panasonic_ec_lock);
	return sysfs_emit(buf, "%d\n", watts);
}

static ssize_t panasonic_pl2_w_store(struct device *dev,
				     struct device_attribute *attr,
				     const char *buf, size_t count)
{
	(void)dev;
	(void)attr;
	return panasonic_ec_do_store(buf, count, panasonic_ec_write_pl2);
}

static ssize_t panasonic_vendor_perf_show(struct device *dev,
					  struct device_attribute *attr,
					  char *buf)
{
	int vendor;
	(void)dev;
	(void)attr;
	mutex_lock(&panasonic_ec_lock);
	vendor = panasonic_ec_state.vendor_perf;
	mutex_unlock(&panasonic_ec_lock);
	return sysfs_emit(buf, "%s\n", panasonic_ec_vendor_perf_name(vendor));
}

static ssize_t panasonic_vendor_perf_store(struct device *dev,
					   struct device_attribute *attr,
					   const char *buf, size_t count)
{
	(void)dev;
	(void)attr;
	return panasonic_ec_do_store(buf, count,
				     panasonic_ec_write_vendor_perf);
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
	unsigned long long acpi_errors, invalid_temp, watchdog, thermal;
	unsigned int handback_retries;
	int handback_pending;
	const char *die_src, *reason;
	(void)dev;
	(void)attr;
	acpi_errors = (unsigned long long)atomic64_read(&panasonic_ec_acpi_errors);
	invalid_temp = (unsigned long long)atomic64_read(&panasonic_ec_invalid_temp);
	mutex_lock(&panasonic_ec_lock);
	watchdog = panasonic_ec_state.watchdog_timeouts;
	thermal = panasonic_ec_state.thermal_trips;
	die_src = panasonic_ec_die_source_name(panasonic_ec_state.die_degraded);
	reason = panasonic_ec_reason_name(panasonic_ec_state.last_reason);
	handback_pending = panasonic_ec_state.handback_pending;
	handback_retries = panasonic_ec_state.handback_retries;
	mutex_unlock(&panasonic_ec_lock);
	return sysfs_emit(buf,
			 "acpi_errors=%llu\ninvalid_temp=%llu\nwatchdog_timeouts=%llu\nthermal_trips=%llu\ndie_source=%s\nlast_reason=%s\nhandback_pending=%d\nhandback_retries=%u\n",
			 acpi_errors, invalid_temp, watchdog, thermal,
			 die_src, reason, handback_pending, handback_retries);
}

static DEVICE_ATTR(panasonic_ownership, 0664, panasonic_ownership_show,
		   panasonic_ownership_store);
static DEVICE_ATTR(pwm1, 0664, pwm1_show, pwm1_store);
static DEVICE_ATTR(pwm1_enable, 0664, pwm1_enable_show, pwm1_enable_store);
static DEVICE_ATTR(power1_cap, 0664, power1_cap_show, power1_cap_store);
static DEVICE_ATTR_RO(power1_cap_min);
static DEVICE_ATTR_RO(power1_cap_max);
static DEVICE_ATTR(panasonic_curve, 0664, panasonic_curve_show,
		   panasonic_curve_store);
static DEVICE_ATTR(panasonic_pl1_w, 0664, panasonic_pl1_w_show,
		   panasonic_pl1_w_store);
static DEVICE_ATTR(panasonic_pl2_w, 0664, panasonic_pl2_w_show,
		   panasonic_pl2_w_store);
static DEVICE_ATTR(panasonic_vendor_perf, 0664, panasonic_vendor_perf_show,
		   panasonic_vendor_perf_store);
static DEVICE_ATTR(panasonic_heartbeat, 0664, panasonic_heartbeat_show,
		   panasonic_heartbeat_store);
static DEVICE_ATTR_RO(panasonic_cefm);
static DEVICE_ATTR_RO(panasonic_eple);
static DEVICE_ATTR_RO(panasonic_pen1);
static DEVICE_ATTR_RO(panasonic_pen2);
static DEVICE_ATTR_RO(panasonic_errors);

static struct attribute *panasonic_ec_attrs[] = {
	&dev_attr_panasonic_ownership.attr,
	&dev_attr_pwm1.attr,
	&dev_attr_pwm1_enable.attr,
	&dev_attr_power1_cap.attr,
	&dev_attr_power1_cap_min.attr,
	&dev_attr_power1_cap_max.attr,
	&dev_attr_panasonic_curve.attr,
	&dev_attr_panasonic_pl1_w.attr,
	&dev_attr_panasonic_pl2_w.attr,
	&dev_attr_panasonic_vendor_perf.attr,
	&dev_attr_panasonic_heartbeat.attr,
	&dev_attr_panasonic_cefm.attr,
	&dev_attr_panasonic_eple.attr,
	&dev_attr_panasonic_pen1.attr,
	&dev_attr_panasonic_pen2.attr,
	&dev_attr_panasonic_errors.attr,
	NULL
};

static const struct attribute_group panasonic_ec_group = {
	.attrs = panasonic_ec_attrs,
};

static const struct attribute_group *panasonic_ec_groups[] = {
	&panasonic_ec_group,
	NULL
};

static int __init panasonic_ec_init(void)
{
	const char *dmi_name;
	acpi_status status;
	int ret;
	if (!panasonic_ec_heartbeat_timeout_valid(panasonic_ec_heartbeat_timeout))
		return -EINVAL;
	dmi_name = dmi_get_system_info(DMI_PRODUCT_NAME);
	if (!panasonic_ec_dmi_allowed(dmi_name))
		return -ENODEV;
	status = acpi_get_handle(NULL, PANASONIC_EC_ACPI_PATH,
				 &panasonic_ec_handle);
	if (ACPI_FAILURE(status) || !panasonic_ec_handle)
		return -ENODEV;
	status = acpi_get_handle(NULL, PANASONIC_EC_FSL_PATH,
				 &panasonic_ec_fsl_handle);
	if (ACPI_FAILURE(status) || !panasonic_ec_fsl_handle) {
		panasonic_ec_handle = NULL;
		return -ENODEV;
	}
	panasonic_ec_state_init(&panasonic_ec_state);
	if (IS_ERR_OR_NULL(thermal_zone_get_zone_by_name("x86_pkg_temp")) &&
	    IS_ERR_OR_NULL(thermal_zone_get_zone_by_name("TCPU"))) {
		panasonic_ec_state.die_degraded = 1;
		panasonic_ec_die_warned = true;
		pr_warn("panasonic_ec: die thermal source unavailable; using EC skin/VR\n");
	}
	panasonic_ec_root = root_device_register(PANASONIC_EC_NAME);
	if (IS_ERR(panasonic_ec_root)) {
		ret = PTR_ERR(panasonic_ec_root);
		panasonic_ec_root = NULL;
		goto err_handles;
	}
	panasonic_ec_hwmon = hwmon_device_register_with_info(
		panasonic_ec_root, PANASONIC_EC_NAME, NULL,
		&panasonic_ec_chip_info, panasonic_ec_groups);
	if (IS_ERR(panasonic_ec_hwmon)) {
		ret = PTR_ERR(panasonic_ec_hwmon);
		panasonic_ec_hwmon = NULL;
		root_device_unregister(panasonic_ec_root);
		panasonic_ec_root = NULL;
		goto err_handles;
	}
	INIT_DELAYED_WORK(&panasonic_ec_watchdog_work,
			  panasonic_ec_watchdog_workfn);
	INIT_DELAYED_WORK(&panasonic_ec_thermal_work,
			  panasonic_ec_thermal_workfn);
	atomic_set(&panasonic_ec_exiting, 0);
	atomic_set(&panasonic_ec_paused, 0);
	ret = register_pm_notifier(&panasonic_ec_pm_nb);
	if (ret)
		goto err_hwmon;
	panasonic_ec_pm_registered = true;
	ret = register_reboot_notifier(&panasonic_ec_reboot_nb);
	if (ret)
		goto err_pm;
	panasonic_ec_reboot_registered = true;
	schedule_delayed_work(&panasonic_ec_watchdog_work, HZ);
	schedule_delayed_work(&panasonic_ec_thermal_work, HZ);
	return 0;
err_pm:
	unregister_pm_notifier(&panasonic_ec_pm_nb);
	panasonic_ec_pm_registered = false;
err_hwmon:
	hwmon_device_unregister(panasonic_ec_hwmon);
	panasonic_ec_hwmon = NULL;
	root_device_unregister(panasonic_ec_root);
	panasonic_ec_root = NULL;
err_handles:
	panasonic_ec_handle = NULL;
	panasonic_ec_fsl_handle = NULL;
	return ret;
}

static void __exit panasonic_ec_exit(void)
{
	unsigned long errors = 0;
	atomic_set(&panasonic_ec_exiting, 1);
	atomic_set(&panasonic_ec_paused, 1);
	if (panasonic_ec_pm_registered) {
		unregister_pm_notifier(&panasonic_ec_pm_nb);
		panasonic_ec_pm_registered = false;
	}
	if (panasonic_ec_reboot_registered) {
		unregister_reboot_notifier(&panasonic_ec_reboot_nb);
		panasonic_ec_reboot_registered = false;
	}
	cancel_delayed_work_sync(&panasonic_ec_watchdog_work);
	cancel_delayed_work_sync(&panasonic_ec_thermal_work);
	if (!IS_ERR_OR_NULL(panasonic_ec_hwmon)) {
		hwmon_device_unregister(panasonic_ec_hwmon);
		panasonic_ec_hwmon = NULL;
	}
	if (!IS_ERR_OR_NULL(panasonic_ec_root)) {
		root_device_unregister(panasonic_ec_root);
		panasonic_ec_root = NULL;
	}
	mutex_lock(&panasonic_ec_lock);
	if (panasonic_ec_state.ownership == PANASONIC_EC_OWNER_MANAGED) {
		panasonic_ec_state.last_reason = PANASONIC_EC_REASON_EXIT;
		panasonic_ec_exit_handback(&panasonic_ec_state, 1,
					   panasonic_ec_exec_op, NULL, &errors);
	}
	mutex_unlock(&panasonic_ec_lock);
	if (errors)
		atomic64_add(errors, &panasonic_ec_acpi_errors);
	panasonic_ec_handle = NULL;
	panasonic_ec_fsl_handle = NULL;
}

module_init(panasonic_ec_init);
module_exit(panasonic_ec_exit);
MODULE_LICENSE("GPL");
MODULE_AUTHOR("sv-next");
MODULE_DESCRIPTION("Panasonic CF-SV1 EC telemetry and M3 managed-write driver");
