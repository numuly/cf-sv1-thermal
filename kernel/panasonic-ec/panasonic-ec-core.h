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

enum panasonic_ec_op_kind {
	PANASONIC_EC_OP_FSL = 0,
	PANASONIC_EC_OP_SEFM = 1,
	PANASONIC_EC_OP_SEPL = 2,
	PANASONIC_EC_OP_EC88 = 3,
};

struct panasonic_ec_state {
	int ownership;
	int pwm_mode;
	int curve;
	int override_pct;
	int pl_active;
	int last_pl_w;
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

/* PL write keeps manual _FSL override: no Fsl(0). */
static inline int panasonic_ec_plan_pl(struct panasonic_ec_plan *p, int curve,
				       int watts)
{
	if (!p || watts < PANASONIC_EC_PL_MIN_W ||
	    watts > PANASONIC_EC_PL_MAX_W)
		return -1;
	p->count = 0;
	if (panasonic_ec_plan_add(p, PANASONIC_EC_OP_SEFM, 0, 0, 0, 0) != 0)
		return -1;
	if (panasonic_ec_plan_add(p, PANASONIC_EC_OP_SEPL, 1, 0, 0, 0) != 0)
		return -1;
	if (panasonic_ec_plan_ec88(p, PANASONIC_EC_CURVE_REG, curve, 0) != 0)
		return -1;
	if (panasonic_ec_plan_ec88(p, PANASONIC_EC_PL1_REG, watts,
				   PANASONIC_EC_PL_EPLT) != 0)
		return -1;
	return panasonic_ec_plan_ec88(p, PANASONIC_EC_PL2_REG, watts,
				      PANASONIC_EC_PL_HI_ZERO);
}

static inline void panasonic_ec_mark_firmware(struct panasonic_ec_state *st)
{
	st->ownership = PANASONIC_EC_OWNER_FIRMWARE;
	st->pwm_mode = PANASONIC_EC_PWM_FIRMWARE;
	st->curve = PANASONIC_EC_CURVE_COOL;
	st->override_pct = 0;
	st->pl_active = 0;
}

/* Execute a best-effort handback once; each failed op is counted. */
static inline void panasonic_ec_fail_safe(struct panasonic_ec_state *st,
					   panasonic_ec_exec_fn exec,
					   void *ctx, unsigned long *errors)
{
	struct panasonic_ec_plan plan;
	int i;

	panasonic_ec_mark_firmware(st);
	if (panasonic_ec_plan_handback(&plan) != 0)
		return;
	for (i = 0; i < plan.count; i++) {
		if (!exec || exec(&plan.ops[i], ctx) != 0) {
			if (errors)
				(*errors)++;
		}
	}
}

static inline int panasonic_ec_exec_plan(struct panasonic_ec_state *st,
					 const struct panasonic_ec_plan *plan,
					 panasonic_ec_exec_fn exec, void *ctx,
					 unsigned long *errors)
{
	int i;

	for (i = 0; i < plan->count; i++) {
		if (!exec || exec(&plan->ops[i], ctx) != 0) {
			if (errors)
				(*errors)++;
			panasonic_ec_fail_safe(st, exec, ctx, errors);
			return PANASONIC_EC_RET_EIO;
		}
	}
	return 0;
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
	if (owner == PANASONIC_EC_OWNER_MANAGED) {
		st->ownership = PANASONIC_EC_OWNER_MANAGED;
		st->pwm_mode = PANASONIC_EC_PWM_AUTO;
	} else {
		st->ownership = PANASONIC_EC_OWNER_FIRMWARE;
		st->pwm_mode = PANASONIC_EC_PWM_FIRMWARE;
	}
	st->curve = PANASONIC_EC_CURVE_COOL;
	st->override_pct = 0;
	st->pl_active = 0;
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
		if (st->ownership != PANASONIC_EC_OWNER_MANAGED)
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
	if (panasonic_ec_plan_pl(&plan, st->curve, watts) != 0)
		return PANASONIC_EC_RET_EIO;
	ret = panasonic_ec_exec_plan(st, &plan, exec, ctx, errors);
	if (ret)
		return ret;
	st->last_pl_w = watts;
	st->pl_active = 1;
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
