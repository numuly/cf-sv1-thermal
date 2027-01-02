/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef PANASONIC_EC_CORE_H
#define PANASONIC_EC_CORE_H
/*
 * Pure helpers/state machine shared by the kernel module and host self-tests.
 * No kernel-only types or headers are used here.
 */
#define PANASONIC_EC_RET_EPERM	(-1)
#define PANASONIC_EC_RET_EIO	(-5)
#define PANASONIC_EC_RET_EINVAL	(-22)
#define PANASONIC_EC_PL_MIN_W		3
#define PANASONIC_EC_PL_MAX_W		20
#define PANASONIC_EC_PL_MIN_UW		3000000ULL
#define PANASONIC_EC_PL_MAX_UW		20000000ULL
#define PANASONIC_EC_PL_EPLT		0x0A
#define PANASONIC_EC_PL_HI_ZERO		0x00
#define PANASONIC_EC_PWM_PCT_MAX	100
#define PANASONIC_EC_CURVE_REG		0x79
#define PANASONIC_EC_PL1_REG		0xCA
#define PANASONIC_EC_PL2_REG		0xCB
#define PANASONIC_EC_EC88_CMD_B5	0xB5
#define PANASONIC_EC_EC88_ERR		0xFFFFFFFFULL
#define PANASONIC_EC_AML_ERR_SENTINEL	0xFFFFFFFFULL
#define PANASONIC_EC_MAX_PLAN_OPS	8
#define PANASONIC_EC_HEARTBEAT_MIN_S	5
#define PANASONIC_EC_HEARTBEAT_MAX_S	30
#define PANASONIC_EC_HEARTBEAT_DEFAULT_S	15
#define PANASONIC_EC_THERMAL_STREAK	3
#define PANASONIC_EC_HANDBACK_RETRY_MAX	5
#define PANASONIC_EC_HANDBACK_RETRY_WAIT	5
#define PANASONIC_EC_SKIN_CRIT_MC	43000L
#define PANASONIC_EC_VR_CRIT_MC	52000L
#define PANASONIC_EC_DIE_CRIT_MC	90000L
#define PANASONIC_EC_DIE_TEMP_MIN_MC	0L
#define PANASONIC_EC_DIE_TEMP_MAX_MC	200000L
#define PANASONIC_EC_CURVE_COOL		0x00
#define PANASONIC_EC_CURVE_QUIET	0x05
enum panasonic_ec_owner {
	PANASONIC_EC_OWNER_FIRMWARE = 0,
	PANASONIC_EC_OWNER_MANAGED = 1,
};
enum panasonic_ec_pwm_mode {
	PANASONIC_EC_PWM_MANUAL = 1,
	PANASONIC_EC_PWM_AUTO = 2,
	PANASONIC_EC_PWM_FIRMWARE = 3,
};
enum panasonic_ec_vendor_perf {
	PANASONIC_EC_VENDOR_OFF = 0,
	PANASONIC_EC_VENDOR_ON = 1,
};
enum panasonic_ec_op_kind {
	PANASONIC_EC_OP_FSL = 0,
	PANASONIC_EC_OP_SEFM = 1,
	PANASONIC_EC_OP_SEPL = 2,
	PANASONIC_EC_OP_EC88 = 3,
};
enum panasonic_ec_reason {
	PANASONIC_EC_REASON_NONE = 0,
	PANASONIC_EC_REASON_WATCHDOG,
	PANASONIC_EC_REASON_THERMAL,
	PANASONIC_EC_REASON_SUSPEND,
	PANASONIC_EC_REASON_RESUME,
	PANASONIC_EC_REASON_ACPI_FAIL,
	PANASONIC_EC_REASON_REBOOT,
	PANASONIC_EC_REASON_EXIT,
};

struct panasonic_ec_state {
	int ownership;
	int pwm_mode;
	int curve;
	int override_pct;
	int pl_active;
	int last_pl_w;
	int pl1_w;
	int pl2_w;
	int vendor_perf;
	unsigned long heartbeat_deadline;
	unsigned long watchdog_timeouts;
	unsigned long thermal_trips;
	int skin_streak;
	int vr_streak;
	int die_streak;
	int die_degraded;
	int last_reason;
	int handback_pending;
	unsigned int handback_retries;
	unsigned int handback_retry_wait;
};

struct panasonic_ec_op {
	int kind;
	int arg;	/* FSL/SEFM/SEPL operand, or EC88 command */
	int reg;
	int lo;
	int hi;
};

struct panasonic_ec_plan {
	int count;
	struct panasonic_ec_op ops[PANASONIC_EC_MAX_PLAN_OPS];
};

typedef int (*panasonic_ec_exec_fn)(const struct panasonic_ec_op *op,
				    void *ctx);

static inline int panasonic_ec_dmi_allowed(const char *name)
{
	static const char prefix[] = "CFSV1";
	int i;
	if (!name)
		return 0;
	for (i = 0; i < 5; i++) {
		if (name[i] != prefix[i])
			return 0;
	}
	return 1;
}

/* Physical plausibility for die thermal-zone readings (mC): reject all
 * negative values (0 C lower bound) and values above 200 C.
 */
static inline int panasonic_ec_die_temp_valid(long mc)
{
	return mc >= PANASONIC_EC_DIE_TEMP_MIN_MC &&
	       mc <= PANASONIC_EC_DIE_TEMP_MAX_MC;
}

static inline int panasonic_ec_decode_ec50(unsigned long long raw,
					   long *millideg)
{
	unsigned long long value;
	if (!millideg)
		return -1;
	if (raw == 0xFFFFULL || raw >= 0x1088ULL)
		return -1;
	value = raw < 0x0AACULL ? 0x0B10ULL : raw;
	*millideg = (long)(value * 100ULL) - 273150L;
	return 0;
}

static inline void panasonic_ec_state_init(struct panasonic_ec_state *st)
{
	st->ownership = PANASONIC_EC_OWNER_FIRMWARE;
	st->pwm_mode = PANASONIC_EC_PWM_FIRMWARE;
	st->curve = PANASONIC_EC_CURVE_COOL;
	st->override_pct = 0;
	st->pl_active = 0;
	st->last_pl_w = 0;
	st->pl1_w = 0;
	st->pl2_w = 0;
	st->vendor_perf = PANASONIC_EC_VENDOR_OFF;
	st->heartbeat_deadline = 0;
	st->watchdog_timeouts = 0;
	st->thermal_trips = 0;
	st->skin_streak = 0;
	st->vr_streak = 0;
	st->die_streak = 0;
	st->die_degraded = 0;
	st->last_reason = PANASONIC_EC_REASON_NONE;
	st->handback_pending = 0;
	st->handback_retries = 0;
	st->handback_retry_wait = 0;
}

/* Trim at most one trailing newline; reject empty/embedded NUL lengths. */
static inline int panasonic_ec_trim(const char *buf, unsigned long len,
				    unsigned long *out)
{
	if (!buf || !out || len == 0)
		return -1;
	if (buf[len - 1] == '\n')
		len--;
	if (len == 0)
		return -1;
	*out = len;
	return 0;
}

static inline int panasonic_ec_match(const char *buf, unsigned long len,
				     const char *tok)
{
	unsigned long i = 0;
	if (!buf || !tok)
		return 0;
	if (panasonic_ec_trim(buf, len, &len) != 0)
		return 0;
	while (tok[i]) {
		if (i >= len || buf[i] != tok[i])
			return 0;
		i++;
	}
	return i == len;
}

static inline int panasonic_ec_parse_u64(const char *buf, unsigned long len,
					 unsigned long long *out)
{
	unsigned long long val = 0;
	unsigned long i;
	const unsigned long long max = (unsigned long long)-1;
	if (!out || panasonic_ec_trim(buf, len, &len) != 0)
		return -1;
	for (i = 0; i < len; i++) {
		unsigned int d;
		if (buf[i] < '0' || buf[i] > '9')
			return -1;
		d = (unsigned int)(buf[i] - '0');
		if (val > (max - d) / 10ULL)
			return -1;
		val = val * 10ULL + d;
	}
	*out = val;
	return 0;
}

static inline int panasonic_ec_parse_owner(const char *buf, unsigned long len)
{
	if (panasonic_ec_match(buf, len, "firmware"))
		return PANASONIC_EC_OWNER_FIRMWARE;
	if (panasonic_ec_match(buf, len, "managed"))
		return PANASONIC_EC_OWNER_MANAGED;
	return -1;
}

static inline int panasonic_ec_parse_curve(const char *buf, unsigned long len)
{
	if (panasonic_ec_match(buf, len, "cool"))
		return PANASONIC_EC_CURVE_COOL;
	if (panasonic_ec_match(buf, len, "quiet"))
		return PANASONIC_EC_CURVE_QUIET;
	return -1;
}

static inline int panasonic_ec_heartbeat_timeout_valid(int timeout)
{
	return timeout >= PANASONIC_EC_HEARTBEAT_MIN_S &&
	       timeout <= PANASONIC_EC_HEARTBEAT_MAX_S;
}

static inline void panasonic_ec_heartbeat_touch(struct panasonic_ec_state *st, unsigned long now, unsigned long timeout)
{
	if (st && timeout)
		st->heartbeat_deadline = now + timeout;
}

static inline void panasonic_ec_heartbeat_clear(struct panasonic_ec_state *st)
{
	if (st)
		st->heartbeat_deadline = 0;
}

static inline int panasonic_ec_heartbeat_expired(const struct panasonic_ec_state *st, unsigned long now)
{
	return st && st->ownership == PANASONIC_EC_OWNER_MANAGED &&
	       st->heartbeat_deadline && now >= st->heartbeat_deadline;
}

static inline int panasonic_ec_write_heartbeat(struct panasonic_ec_state *st, int allow_writes, const char *buf, unsigned long len, unsigned long now, unsigned long timeout)
{
	if (!allow_writes || !st)
		return PANASONIC_EC_RET_EPERM;
	if (!panasonic_ec_match(buf, len, "1"))
		return PANASONIC_EC_RET_EINVAL;
	if (st->ownership != PANASONIC_EC_OWNER_MANAGED)
		return PANASONIC_EC_RET_EPERM;
	panasonic_ec_heartbeat_touch(st, now, timeout);
	return 0;
}

static inline const char *panasonic_ec_reason_name(int reason)
{
	static const char *const names[] = {
		"none", "watchdog", "thermal", "suspend", "resume",
		"acpi_fail", "reboot", "exit"
	};
	if (reason < 0 || reason >= (int)(sizeof(names) / sizeof(names[0])))
		return "none";
	return names[reason];
}

static inline const char *panasonic_ec_die_source_name(int degraded)
{
	return degraded ? "degraded" : "ok";
}

static inline int panasonic_ec_parse_pwm_pct(const char *buf,
					     unsigned long len)
{
	unsigned long long val;
	if (panasonic_ec_parse_u64(buf, len, &val) != 0 ||
	    val > PANASONIC_EC_PWM_PCT_MAX)
		return -1;
	return (int)val;
}

static inline int panasonic_ec_parse_pwm_mode(const char *buf,
					      unsigned long len)
{
	unsigned long long val;
	if (panasonic_ec_parse_u64(buf, len, &val) != 0 ||
	    val < PANASONIC_EC_PWM_MANUAL || val > PANASONIC_EC_PWM_FIRMWARE)
		return -1;
	return (int)val;
}

static inline int panasonic_ec_parse_pl_uw(const char *buf, unsigned long len)
{
	unsigned long long val;
	unsigned long long watts;
	if (panasonic_ec_parse_u64(buf, len, &val) != 0)
		return -1;
	if (val < PANASONIC_EC_PL_MIN_UW || val > PANASONIC_EC_PL_MAX_UW)
		return -1;
	if (val % 1000000ULL != 0)
		return -1;
	watts = val / 1000000ULL;
	if (watts < PANASONIC_EC_PL_MIN_W || watts > PANASONIC_EC_PL_MAX_W)
		return -1;
	return (int)watts;
}

static inline int panasonic_ec_parse_pl_w(const char *buf, unsigned long len)
{
	unsigned long long val;
	if (panasonic_ec_parse_u64(buf, len, &val) != 0)
		return -1;
	if (val < PANASONIC_EC_PL_MIN_W || val > PANASONIC_EC_PL_MAX_W)
		return -1;
	return (int)val;
}

static inline int panasonic_ec_parse_vendor_perf(const char *buf,
						 unsigned long len)
{
	if (panasonic_ec_match(buf, len, "on"))
		return PANASONIC_EC_VENDOR_ON;
	if (panasonic_ec_match(buf, len, "off"))
		return PANASONIC_EC_VENDOR_OFF;
	return -1;
}

static inline const char *panasonic_ec_vendor_perf_name(int vendor)
{
	return vendor == PANASONIC_EC_VENDOR_ON ? "on" : "off";
}

static inline int panasonic_ec_plan_add(struct panasonic_ec_plan *p, int kind,
					int arg, int reg, int lo, int hi)
{
	if (!p || p->count >= PANASONIC_EC_MAX_PLAN_OPS)
		return -1;
	p->ops[p->count].kind = kind;
	p->ops[p->count].arg = arg;
	p->ops[p->count].reg = reg;
	p->ops[p->count].lo = lo;
	p->ops[p->count].hi = hi;
	p->count++;
	return 0;
}

static inline int panasonic_ec_plan_ec88(struct panasonic_ec_plan *p, int reg,
					 int lo, int hi)
{
	return panasonic_ec_plan_add(p, PANASONIC_EC_OP_EC88,
				     PANASONIC_EC_EC88_CMD_B5, reg, lo, hi);
}

static inline int panasonic_ec_plan_fsl(struct panasonic_ec_plan *p, int step)
{
	if (step < 0 || step > PANASONIC_EC_PWM_PCT_MAX)
		return -1;
	return panasonic_ec_plan_add(p, PANASONIC_EC_OP_FSL, step, 0, 0, 0);
}

/* Release _FSL then write the requested curve (constraint 1). */
static inline int panasonic_ec_plan_curve(struct panasonic_ec_plan *p,
					  int curve)
{
	if (!p)
		return -1;
	p->count = 0;
	if (panasonic_ec_plan_fsl(p, 0) != 0)
		return -1;
	return panasonic_ec_plan_ec88(p, PANASONIC_EC_CURVE_REG, curve, 0);
}

/* takeover/handback: Fsl(0) -> SEFM(0) -> SEPL(1) -> curve(cool). */
static inline int panasonic_ec_plan_handback(struct panasonic_ec_plan *p)
{
	if (!p)
		return -1;
	p->count = 0;
	if (panasonic_ec_plan_fsl(p, 0) != 0)
		return -1;
	if (panasonic_ec_plan_add(p, PANASONIC_EC_OP_SEFM, 0, 0, 0, 0) != 0)
		return -1;
	if (panasonic_ec_plan_add(p, PANASONIC_EC_OP_SEPL, 1, 0, 0, 0) != 0)
		return -1;
	return panasonic_ec_plan_ec88(p, PANASONIC_EC_CURVE_REG,
				      PANASONIC_EC_CURVE_COOL, 0);
}

/* Normal suspend handback: release _FSL then return bounded PL.
 * No SEFM(0) and no 0x79 write; failures fall back to full handback.
 */
static inline int panasonic_ec_plan_suspend_handback(struct panasonic_ec_plan *p)
{
	if (!p)
		return -1;
	p->count = 0;
	if (panasonic_ec_plan_fsl(p, 0) != 0)
		return -1;
	return panasonic_ec_plan_add(p, PANASONIC_EC_OP_SEPL, 1, 0, 0, 0);
}

/* PL pair write keeps manual _FSL override: no Fsl(0). */
static inline int panasonic_ec_plan_pl(struct panasonic_ec_plan *p, int curve,
				       int pl1_w, int pl2_w)
{
	if (!p ||
	    pl1_w < PANASONIC_EC_PL_MIN_W || pl1_w > PANASONIC_EC_PL_MAX_W ||
	    pl2_w < PANASONIC_EC_PL_MIN_W || pl2_w > PANASONIC_EC_PL_MAX_W)
		return -1;
	p->count = 0;
	if (panasonic_ec_plan_add(p, PANASONIC_EC_OP_SEFM, 0, 0, 0, 0) != 0)
		return -1;
	if (panasonic_ec_plan_add(p, PANASONIC_EC_OP_SEPL, 1, 0, 0, 0) != 0)
		return -1;
	if (panasonic_ec_plan_ec88(p, PANASONIC_EC_CURVE_REG, curve, 0) != 0)
		return -1;
	if (panasonic_ec_plan_ec88(p, PANASONIC_EC_PL1_REG, pl1_w,
				   PANASONIC_EC_PL_EPLT) != 0)
		return -1;
	return panasonic_ec_plan_ec88(p, PANASONIC_EC_PL2_REG, pl2_w,
				      PANASONIC_EC_PL_HI_ZERO);
}

/* vendor perf on: release _FSL, enter 0xFF via SEPL(0), reassert curve. */
static inline int panasonic_ec_plan_vendor_on(struct panasonic_ec_plan *p,
					      int curve)
{
	if (!p)
		return -1;
	p->count = 0;
	if (panasonic_ec_plan_fsl(p, 0) != 0)
		return -1;
	if (panasonic_ec_plan_add(p, PANASONIC_EC_OP_SEFM, 0, 0, 0, 0) != 0)
		return -1;
	if (panasonic_ec_plan_add(p, PANASONIC_EC_OP_SEPL, 0, 0, 0, 0) != 0)
		return -1;
	return panasonic_ec_plan_ec88(p, PANASONIC_EC_CURVE_REG, curve, 0);
}

/* vendor perf off: leave 0xFF via SEPL(1), reassert curve and PL pair. */
static inline int panasonic_ec_plan_vendor_off(struct panasonic_ec_plan *p,
					       int curve, int pl1_w, int pl2_w)
{
	if (!p)
		return -1;
	if (pl1_w != 0 &&
	    (pl1_w < PANASONIC_EC_PL_MIN_W || pl1_w > PANASONIC_EC_PL_MAX_W))
		return -1;
	if (pl2_w != 0 &&
	    (pl2_w < PANASONIC_EC_PL_MIN_W || pl2_w > PANASONIC_EC_PL_MAX_W))
		return -1;
	p->count = 0;
	if (panasonic_ec_plan_add(p, PANASONIC_EC_OP_SEFM, 0, 0, 0, 0) != 0)
		return -1;
	if (panasonic_ec_plan_add(p, PANASONIC_EC_OP_SEPL, 1, 0, 0, 0) != 0)
		return -1;
	if (panasonic_ec_plan_ec88(p, PANASONIC_EC_CURVE_REG, curve, 0) != 0)
		return -1;
	if (pl1_w != 0 && pl2_w != 0) {
		if (panasonic_ec_plan_ec88(p, PANASONIC_EC_PL1_REG, pl1_w,
					   PANASONIC_EC_PL_EPLT) != 0)
			return -1;
		if (panasonic_ec_plan_ec88(p, PANASONIC_EC_PL2_REG, pl2_w,
					   PANASONIC_EC_PL_HI_ZERO) != 0)
			return -1;
	}
	return 0;
}

/* Software firmware-owned state. Setting curve=cool here is kernel bookkeeping
 * only: it does not write 0x79 and is not proof the EC curve became COOL.
 */
static inline void panasonic_ec_mark_firmware(struct panasonic_ec_state *st)
{
	if (!st)
		return;
	st->ownership = PANASONIC_EC_OWNER_FIRMWARE;
	st->pwm_mode = PANASONIC_EC_PWM_FIRMWARE;
	st->curve = PANASONIC_EC_CURVE_COOL;
	st->override_pct = 0;
	st->pl_active = 0;
	st->vendor_perf = PANASONIC_EC_VENDOR_OFF;
	st->heartbeat_deadline = 0;
	st->skin_streak = 0;
	st->vr_streak = 0;
	st->die_streak = 0;
}

/* Confirm the hardware handback landed: drop any pending retry state. */
static inline void panasonic_ec_handback_confirm(struct panasonic_ec_state *st)
{
	if (!st)
		return;
	st->handback_pending = 0;
	st->handback_retries = 0;
	st->handback_retry_wait = 0;
}

/* Execute a best-effort handback once; each failed op is counted. Any
 * failure keeps a pending retry marker for the watchdog work to retry with
 * a bounded count instead of issuing unbounded AML writes.
 */
static inline void panasonic_ec_fail_safe(struct panasonic_ec_state *st,
					   panasonic_ec_exec_fn exec,
					   void *ctx, unsigned long *errors)
{
	struct panasonic_ec_plan plan;
	int i;
	int failed = 0;
	if (!st)
		return;
	panasonic_ec_mark_firmware(st);
	if (panasonic_ec_plan_handback(&plan) != 0) {
		st->handback_pending = 1;
		st->handback_retries = 0;
		st->handback_retry_wait = PANASONIC_EC_HANDBACK_RETRY_WAIT;
		return;
	}
	for (i = 0; i < plan.count; i++) {
		if (!exec || exec(&plan.ops[i], ctx) != 0) {
			if (errors)
				(*errors)++;
			failed = 1;
		}
	}
	if (failed) {
		st->handback_pending = 1;
		st->handback_retries = 0;
		st->handback_retry_wait = PANASONIC_EC_HANDBACK_RETRY_WAIT;
	} else {
		panasonic_ec_handback_confirm(st);
	}
}

/* Bounded watchdog retry of a failed handback. Never restores MANAGED or
 * changes last_reason; never writes when nothing is pending or the retry
 * budget is exhausted. The first retry runs once the countdown reaches zero.
 */
static inline void panasonic_ec_handback_retry_step(struct panasonic_ec_state *st,
						     panasonic_ec_exec_fn exec,
						     void *ctx,
						     unsigned long *errors)
{
	struct panasonic_ec_plan plan;
	int i;
	int failed = 0;
	if (!st || !st->handback_pending)
		return;
	if (st->handback_retries >= PANASONIC_EC_HANDBACK_RETRY_MAX)
		return;
	if (st->handback_retry_wait > 0) {
		st->handback_retry_wait--;
		return;
	}
	if (panasonic_ec_plan_handback(&plan) != 0) {
		st->handback_retries++;
		st->handback_retry_wait = PANASONIC_EC_HANDBACK_RETRY_WAIT;
		st->handback_pending = 1;
		return;
	}
	for (i = 0; i < plan.count; i++) {
		if (!exec || exec(&plan.ops[i], ctx) != 0) {
			if (errors)
				(*errors)++;
			failed = 1;
		}
	}
	if (failed) {
		st->handback_retries++;
		st->handback_retry_wait = PANASONIC_EC_HANDBACK_RETRY_WAIT;
		st->handback_pending = 1;
	} else {
		panasonic_ec_handback_confirm(st);
	}
}

static inline int panasonic_ec_exec_plan(struct panasonic_ec_state *st,
						 const struct panasonic_ec_plan *plan,
						 panasonic_ec_exec_fn exec, void *ctx,
						 unsigned long *errors)
{
	int i;
	if (!plan)
		return PANASONIC_EC_RET_EIO;
	if (plan->count <= 0)
		return 0;
	for (i = 0; i < plan->count; i++) {
		if (!exec || exec(&plan->ops[i], ctx) != 0) {
			if (errors)
				(*errors)++;
			if (st)
				st->last_reason = PANASONIC_EC_REASON_ACPI_FAIL;
			panasonic_ec_fail_safe(st, exec, ctx, errors);
			return PANASONIC_EC_RET_EIO;
		}
	}
	return 0;
}

static inline int panasonic_ec_thermal_step(struct panasonic_ec_state *st, int skin_valid, long skin_mc, int vr_valid, long vr_mc, int die_valid, long die_mc)
{
	int hit = 0;
	if (!st)
		return 0;
	if (skin_valid && skin_mc >= PANASONIC_EC_SKIN_CRIT_MC) {
		if (++st->skin_streak >= PANASONIC_EC_THERMAL_STREAK)
			hit = 1;
	} else {
		st->skin_streak = 0;
	}
	if (vr_valid && vr_mc >= PANASONIC_EC_VR_CRIT_MC) {
		if (++st->vr_streak >= PANASONIC_EC_THERMAL_STREAK)
			hit = 1;
	} else {
		st->vr_streak = 0;
	}
	if (die_valid && die_mc >= PANASONIC_EC_DIE_CRIT_MC) {
		if (++st->die_streak >= PANASONIC_EC_THERMAL_STREAK)
			hit = 1;
	} else {
		st->die_streak = 0;
	}
	if (hit)
		st->skin_streak = st->vr_streak = st->die_streak = 0;
	return hit;
}

static inline void panasonic_ec_watchdog_timeout_event(struct panasonic_ec_state *st, panasonic_ec_exec_fn exec, void *ctx, unsigned long *errors)
{
	if (!st)
		return;
	st->watchdog_timeouts++;
	st->last_reason = PANASONIC_EC_REASON_WATCHDOG;
	panasonic_ec_fail_safe(st, exec, ctx, errors);
}

static inline void panasonic_ec_thermal_trip(struct panasonic_ec_state *st, panasonic_ec_exec_fn exec, void *ctx, unsigned long *errors)
{
	if (!st)
		return;
	st->thermal_trips++;
	st->last_reason = PANASONIC_EC_REASON_THERMAL;
	panasonic_ec_fail_safe(st, exec, ctx, errors);
}

/* Stage A normal suspend: try Fsl(0)->SEPL(1) only. On any failure count the
 * failed op once and run the unchanged four-op fail-safe once; success updates
 * software state only (curve=cool here is not a 0x79 write).
 */
static inline void panasonic_ec_suspend_handback(struct panasonic_ec_state *st,
						  panasonic_ec_exec_fn exec,
						  void *ctx, unsigned long *errors)
{
	struct panasonic_ec_plan plan;
	int i;

	if (!st)
		return;
	if (panasonic_ec_plan_suspend_handback(&plan) != 0) {
		panasonic_ec_fail_safe(st, exec, ctx, errors);
		return;
	}
	for (i = 0; i < plan.count; i++) {
		if (!exec || exec(&plan.ops[i], ctx) != 0) {
			if (errors)
				(*errors)++;
			panasonic_ec_fail_safe(st, exec, ctx, errors);
			return;
		}
	}
	panasonic_ec_mark_firmware(st);
}

static inline void panasonic_ec_suspend_enter(struct panasonic_ec_state *st, panasonic_ec_exec_fn exec, void *ctx, unsigned long *errors)
{
	if (!st)
		return;
	st->last_reason = PANASONIC_EC_REASON_SUSPEND;
	if (st->ownership == PANASONIC_EC_OWNER_MANAGED) {
		if (st->vendor_perf == PANASONIC_EC_VENDOR_OFF)
			panasonic_ec_suspend_handback(st, exec, ctx, errors);
		else
			panasonic_ec_fail_safe(st, exec, ctx, errors);
	} else {
		panasonic_ec_mark_firmware(st);
	}
	st->heartbeat_deadline = 0;
}

static inline void panasonic_ec_resume_state(struct panasonic_ec_state *st)
{
	if (!st)
		return;
	panasonic_ec_mark_firmware(st);
	st->heartbeat_deadline = 0;
	st->last_reason = PANASONIC_EC_REASON_RESUME;
}

static inline void panasonic_ec_reboot_event(struct panasonic_ec_state *st, panasonic_ec_exec_fn exec, void *ctx, unsigned long *errors)
{
	if (!st)
		return;
	st->last_reason = PANASONIC_EC_REASON_REBOOT;
	if (st->ownership == PANASONIC_EC_OWNER_MANAGED)
		panasonic_ec_fail_safe(st, exec, ctx, errors);
	else
		panasonic_ec_mark_firmware(st);
}

static inline int panasonic_ec_write_ownership(struct panasonic_ec_state *st,
						int allow_writes,
						const char *buf, unsigned long len,
						panasonic_ec_exec_fn exec,
						void *ctx, unsigned long *errors)
{
	struct panasonic_ec_plan plan;
	int owner, ret;
	if (!allow_writes || !st)
		return PANASONIC_EC_RET_EPERM;
	owner = panasonic_ec_parse_owner(buf, len);
	if (owner < 0)
		return PANASONIC_EC_RET_EINVAL;
	if (panasonic_ec_plan_handback(&plan) != 0)
		return PANASONIC_EC_RET_EIO;
	ret = panasonic_ec_exec_plan(st, &plan, exec, ctx, errors);
	if (ret)
		return ret;
	panasonic_ec_handback_confirm(st);
	if (owner == PANASONIC_EC_OWNER_MANAGED) {
		st->ownership = PANASONIC_EC_OWNER_MANAGED;
		st->pwm_mode = PANASONIC_EC_PWM_AUTO;
		st->curve = PANASONIC_EC_CURVE_COOL;
		st->override_pct = 0;
		st->pl_active = 0;
		st->vendor_perf = PANASONIC_EC_VENDOR_OFF;
		st->skin_streak = 0;
		st->vr_streak = 0;
		st->die_streak = 0;
	} else {
		panasonic_ec_mark_firmware(st);
	}
	return 0;
}

static inline int panasonic_ec_write_pwm_enable(struct panasonic_ec_state *st,
						int allow_writes,
						const char *buf, unsigned long len,
						panasonic_ec_exec_fn exec,
						void *ctx, unsigned long *errors)
{
	struct panasonic_ec_plan plan;
	int mode, ret;
	if (!allow_writes || !st)
		return PANASONIC_EC_RET_EPERM;
	mode = panasonic_ec_parse_pwm_mode(buf, len);
	if (mode < 0)
		return PANASONIC_EC_RET_EINVAL;
	if (mode == PANASONIC_EC_PWM_MANUAL) {
		if (st->ownership != PANASONIC_EC_OWNER_MANAGED ||
		    st->vendor_perf != PANASONIC_EC_VENDOR_OFF)
			return PANASONIC_EC_RET_EPERM;
		st->pwm_mode = PANASONIC_EC_PWM_MANUAL;
		return 0;
	}
	if (mode == PANASONIC_EC_PWM_AUTO) {
		if (st->ownership != PANASONIC_EC_OWNER_MANAGED)
			return PANASONIC_EC_RET_EPERM;
		if (panasonic_ec_plan_curve(&plan, st->curve) != 0)
			return PANASONIC_EC_RET_EIO;
		ret = panasonic_ec_exec_plan(st, &plan, exec, ctx, errors);
		if (ret)
			return ret;
		st->pwm_mode = PANASONIC_EC_PWM_AUTO;
		st->override_pct = 0;
		return 0;
	}
	/* mode 3: firmware handback, same sequence as ownership=firmware. */
	if (panasonic_ec_plan_handback(&plan) != 0)
		return PANASONIC_EC_RET_EIO;
	ret = panasonic_ec_exec_plan(st, &plan, exec, ctx, errors);
	if (ret)
		return ret;
	panasonic_ec_handback_confirm(st);
	panasonic_ec_mark_firmware(st);
	return 0;
}

static inline int panasonic_ec_write_pwm(struct panasonic_ec_state *st,
					 int allow_writes,
					 const char *buf, unsigned long len,
					 panasonic_ec_exec_fn exec,
					 void *ctx, unsigned long *errors)
{
	struct panasonic_ec_plan plan;
	int pct, ret;
	if (!allow_writes || !st)
		return PANASONIC_EC_RET_EPERM;
	pct = panasonic_ec_parse_pwm_pct(buf, len);
	if (pct < 0)
		return PANASONIC_EC_RET_EINVAL;
	if (st->ownership != PANASONIC_EC_OWNER_MANAGED)
		return PANASONIC_EC_RET_EPERM;
	if (pct == 0) {
		if (panasonic_ec_plan_curve(&plan, st->curve) != 0)
			return PANASONIC_EC_RET_EIO;
		ret = panasonic_ec_exec_plan(st, &plan, exec, ctx, errors);
		if (ret)
			return ret;
		st->override_pct = 0;
		st->pwm_mode = PANASONIC_EC_PWM_AUTO;
		return 0;
	}
	if (st->vendor_perf != PANASONIC_EC_VENDOR_OFF)
		return PANASONIC_EC_RET_EPERM;
	if (st->pwm_mode != PANASONIC_EC_PWM_MANUAL)
		return PANASONIC_EC_RET_EPERM;
	plan.count = 0;
	if (panasonic_ec_plan_fsl(&plan, pct) != 0)
		return PANASONIC_EC_RET_EIO;
	ret = panasonic_ec_exec_plan(st, &plan, exec, ctx, errors);
	if (ret)
		return ret;
	st->override_pct = pct;
	return 0;
}

static inline int panasonic_ec_write_power_cap(struct panasonic_ec_state *st,
					       int allow_writes,
					       const char *buf,
					       unsigned long len,
					       panasonic_ec_exec_fn exec,
					       void *ctx,
					       unsigned long *errors)
{
	struct panasonic_ec_plan plan;
	int watts, ret;
	if (!allow_writes || !st)
		return PANASONIC_EC_RET_EPERM;
	watts = panasonic_ec_parse_pl_uw(buf, len);
	if (watts < 0)
		return PANASONIC_EC_RET_EINVAL;
	if (st->ownership != PANASONIC_EC_OWNER_MANAGED)
		return PANASONIC_EC_RET_EPERM;
	if (panasonic_ec_plan_pl(&plan, st->curve, watts, watts) != 0)
		return PANASONIC_EC_RET_EIO;
	ret = panasonic_ec_exec_plan(st, &plan, exec, ctx, errors);
	if (ret)
		return ret;
	st->pl1_w = watts;
	st->pl2_w = watts;
	st->last_pl_w = watts;
	st->pl_active = 1;
	st->vendor_perf = PANASONIC_EC_VENDOR_OFF;
	return 0;
}

static inline int panasonic_ec_write_pl1(struct panasonic_ec_state *st,
					 int allow_writes,
					 const char *buf, unsigned long len,
					 panasonic_ec_exec_fn exec,
					 void *ctx, unsigned long *errors)
{
	struct panasonic_ec_plan plan;
	int watts, pl2, ret;
	if (!allow_writes || !st)
		return PANASONIC_EC_RET_EPERM;
	watts = panasonic_ec_parse_pl_w(buf, len);
	if (watts < 0)
		return PANASONIC_EC_RET_EINVAL;
	if (st->ownership != PANASONIC_EC_OWNER_MANAGED)
		return PANASONIC_EC_RET_EPERM;
	pl2 = st->pl2_w ? st->pl2_w : watts;
	if (panasonic_ec_plan_pl(&plan, st->curve, watts, pl2) != 0)
		return PANASONIC_EC_RET_EIO;
	ret = panasonic_ec_exec_plan(st, &plan, exec, ctx, errors);
	if (ret)
		return ret;
	st->pl1_w = watts;
	st->pl2_w = pl2;
	st->last_pl_w = watts;
	st->pl_active = 1;
	st->vendor_perf = PANASONIC_EC_VENDOR_OFF;
	return 0;
}

static inline int panasonic_ec_write_pl2(struct panasonic_ec_state *st,
					 int allow_writes,
					 const char *buf, unsigned long len,
					 panasonic_ec_exec_fn exec,
					 void *ctx, unsigned long *errors)
{
	struct panasonic_ec_plan plan;
	int watts, pl1, ret;
	if (!allow_writes || !st)
		return PANASONIC_EC_RET_EPERM;
	watts = panasonic_ec_parse_pl_w(buf, len);
	if (watts < 0)
		return PANASONIC_EC_RET_EINVAL;
	if (st->ownership != PANASONIC_EC_OWNER_MANAGED)
		return PANASONIC_EC_RET_EPERM;
	pl1 = st->pl1_w ? st->pl1_w : watts;
	if (panasonic_ec_plan_pl(&plan, st->curve, pl1, watts) != 0)
		return PANASONIC_EC_RET_EIO;
	ret = panasonic_ec_exec_plan(st, &plan, exec, ctx, errors);
	if (ret)
		return ret;
	st->pl1_w = pl1;
	st->pl2_w = watts;
	st->last_pl_w = pl1;
	st->pl_active = 1;
	st->vendor_perf = PANASONIC_EC_VENDOR_OFF;
	return 0;
}

static inline int panasonic_ec_write_vendor_perf(struct panasonic_ec_state *st,
						 int allow_writes,
						 const char *buf,
						 unsigned long len,
						 panasonic_ec_exec_fn exec,
						 void *ctx,
						 unsigned long *errors)
{
	struct panasonic_ec_plan plan;
	int force_off, target, ret;
	if (!allow_writes || !st)
		return PANASONIC_EC_RET_EPERM;
	force_off = 0;
	if (panasonic_ec_match(buf, len, "off-force")) {
		target = PANASONIC_EC_VENDOR_OFF;
		force_off = 1;
	} else {
		target = panasonic_ec_parse_vendor_perf(buf, len);
	}
	if (target < 0)
		return PANASONIC_EC_RET_EINVAL;
	if (st->ownership != PANASONIC_EC_OWNER_MANAGED)
		return PANASONIC_EC_RET_EPERM;
	if (st->vendor_perf == target && !force_off)
		return 0;
	if (target == PANASONIC_EC_VENDOR_ON) {
		if (panasonic_ec_plan_vendor_on(&plan, st->curve) != 0)
			return PANASONIC_EC_RET_EIO;
		ret = panasonic_ec_exec_plan(st, &plan, exec, ctx, errors);
		if (ret)
			return ret;
		st->vendor_perf = PANASONIC_EC_VENDOR_ON;
		st->pwm_mode = PANASONIC_EC_PWM_AUTO;
		st->override_pct = 0;
		st->pl_active = 0;
		return 0;
	}
	if (panasonic_ec_plan_vendor_off(&plan, st->curve,
					 st->pl1_w, st->pl2_w) != 0)
		return PANASONIC_EC_RET_EIO;
	ret = panasonic_ec_exec_plan(st, &plan, exec, ctx, errors);
	if (ret)
		return ret;
	st->vendor_perf = PANASONIC_EC_VENDOR_OFF;
	st->pl_active = (st->pl1_w != 0 && st->pl2_w != 0) ? 1 : 0;
	return 0;
}

static inline int panasonic_ec_write_curve(struct panasonic_ec_state *st,
					   int allow_writes,
					   const char *buf, unsigned long len,
					   panasonic_ec_exec_fn exec,
					   void *ctx, unsigned long *errors)
{
	struct panasonic_ec_plan plan;
	int curve, ret;
	if (!allow_writes || !st)
		return PANASONIC_EC_RET_EPERM;
	curve = panasonic_ec_parse_curve(buf, len);
	if (curve < 0)
		return PANASONIC_EC_RET_EINVAL;
	if (st->ownership != PANASONIC_EC_OWNER_MANAGED)
		return PANASONIC_EC_RET_EPERM;
	if (panasonic_ec_plan_curve(&plan, curve) != 0)
		return PANASONIC_EC_RET_EIO;
	ret = panasonic_ec_exec_plan(st, &plan, exec, ctx, errors);
	if (ret)
		return ret;
	st->curve = curve;
	st->override_pct = 0;
	st->pwm_mode = PANASONIC_EC_PWM_AUTO;
	return 0;
}

/* Exit handback: only when unlocked and MANAGED (caller holds lock). */
static inline void panasonic_ec_exit_handback(struct panasonic_ec_state *st,
					      int allow_writes,
					      panasonic_ec_exec_fn exec,
					      void *ctx, unsigned long *errors)
{
	if (!allow_writes || !st ||
	    st->ownership != PANASONIC_EC_OWNER_MANAGED)
		return;
	panasonic_ec_fail_safe(st, exec, ctx, errors);
}

#endif /* PANASONIC_EC_CORE_H */
