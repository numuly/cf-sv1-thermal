#include <stdio.h>
#include <string.h>

#include "panasonic-ec-core.h"

#define MAX_LOG 64

struct mock {
	struct panasonic_ec_op log[MAX_LOG];
	int calls;
	unsigned long long fail_mask;
};

typedef int (*panasonic_ec_write_fn)(struct panasonic_ec_state *, int,
				     const char *, unsigned long,
				     panasonic_ec_exec_fn, void *,
				     unsigned long *);

static int failures;

static void fail(const char *msg)
{
	fprintf(stderr, "FAIL: %s\n", msg);
	failures++;
}

static int mock_exec(const struct panasonic_ec_op *op, void *ctx)
{
	struct mock *m = (struct mock *)ctx;
	int idx;
	if (!m || !op)
		return -1;
	idx = m->calls;
	if (m->calls < MAX_LOG)
		m->log[m->calls] = *op;
	m->calls++;
	if (idx < 64 && ((m->fail_mask >> idx) & 1ULL) != 0)
		return -1;
	return 0;
}

static void expect_int(const char *tag, int got, int want)
{
	if (got != want) {
		fprintf(stderr, "FAIL: %s got %d want %d\n", tag, got, want);
		failures++;
	}
}

static void expect_true(const char *tag, int cond)
{
	if (!cond)
		fail(tag);
}

static void reset_state(struct panasonic_ec_state *st)
{
	memset(st, 0, sizeof(*st));
	panasonic_ec_state_init(st);
}

static void setup_managed(struct panasonic_ec_state *st, int curve)
{
	reset_state(st);
	st->ownership = PANASONIC_EC_OWNER_MANAGED;
	st->curve = curve;
}

static void setup_vendor_on(struct panasonic_ec_state *st)
{
	setup_managed(st, PANASONIC_EC_CURVE_QUIET);
	st->vendor_perf = PANASONIC_EC_VENDOR_ON;
	st->pwm_mode = PANASONIC_EC_PWM_AUTO;
	st->override_pct = 0;
	st->pl1_w = 7;
	st->pl2_w = 9;
	st->last_pl_w = 7;
	st->pl_active = 0;
}

static struct panasonic_ec_op op_fsl(int n)
{
	struct panasonic_ec_op op = { PANASONIC_EC_OP_FSL, n, 0, 0, 0 };
	return op;
}

static struct panasonic_ec_op op_sefm(int n)
{
	struct panasonic_ec_op op = { PANASONIC_EC_OP_SEFM, n, 0, 0, 0 };
	return op;
}

static struct panasonic_ec_op op_sepl(int n)
{
	struct panasonic_ec_op op = { PANASONIC_EC_OP_SEPL, n, 0, 0, 0 };
	return op;
}

static struct panasonic_ec_op op_ec88(int reg, int lo, int hi)
{
	struct panasonic_ec_op op = { PANASONIC_EC_OP_EC88,
		PANASONIC_EC_EC88_CMD_B5, reg, lo, hi };
	return op;
}

static int op_eq(const struct panasonic_ec_op *a,
		 const struct panasonic_ec_op *b)
{
	return a->kind == b->kind && a->arg == b->arg &&
	       a->reg == b->reg && a->lo == b->lo && a->hi == b->hi;
}

static void check_op(const char *tag, const struct mock *m, int idx,
		     struct panasonic_ec_op want)
{
	if (idx >= m->calls) {
		fprintf(stderr, "FAIL: %s missing op[%d]\n", tag, idx);
		failures++;
		return;
	}
	if (!op_eq(&m->log[idx], &want)) {
		fprintf(stderr,
			"FAIL: %s op[%d] mismatch got k=%d a=%d r=%d lo=%d hi=%d want k=%d a=%d r=%d lo=%d hi=%d\n",
			tag, idx, m->log[idx].kind, m->log[idx].arg,
			m->log[idx].reg, m->log[idx].lo, m->log[idx].hi,
			want.kind, want.arg, want.reg, want.lo, want.hi);
		failures++;
	}
}

static void check_calls(const char *tag, const struct mock *m, int want)
{
	if (m->calls != want) {
		fprintf(stderr, "FAIL: %s calls=%d want=%d\n", tag,
			m->calls, want);
		failures++;
	}
}

static void check_handback(const char *tag, const struct mock *m, int base)
{
	check_op(tag, m, base, op_fsl(0));
	check_op(tag, m, base + 1, op_sefm(0));
	check_op(tag, m, base + 2, op_sepl(1));
	check_op(tag, m, base + 3, op_ec88(0x79, 0, 0));
}

static void check_curve_plan(const char *tag, const struct mock *m, int base,
			     int curve)
{
	check_op(tag, m, base, op_fsl(0));
	check_op(tag, m, base + 1, op_ec88(0x79, curve, 0));
}

static void check_pl_plan(const char *tag, const struct mock *m, int base,
			  int curve, int pl1, int pl2)
{
	check_op(tag, m, base, op_sefm(0));
	check_op(tag, m, base + 1, op_sepl(1));
	check_op(tag, m, base + 2, op_ec88(0x79, curve, 0));
	check_op(tag, m, base + 3, op_ec88(0xCA, pl1, 0x0A));
	check_op(tag, m, base + 4, op_ec88(0xCB, pl2, 0x00));
}

static void check_vendor_on_plan(const char *tag, const struct mock *m,
				 int base, int curve)
{
	check_op(tag, m, base, op_fsl(0));
	check_op(tag, m, base + 1, op_sefm(0));
	check_op(tag, m, base + 2, op_sepl(0));
	check_op(tag, m, base + 3, op_ec88(0x79, curve, 0));
}

static void check_vendor_off_plan(const char *tag, const struct mock *m,
				  int base, int curve, int pl1, int pl2)
{
	check_op(tag, m, base, op_sefm(0));
	check_op(tag, m, base + 1, op_sepl(1));
	check_op(tag, m, base + 2, op_ec88(0x79, curve, 0));
	if (pl1 && pl2) {
		check_op(tag, m, base + 3, op_ec88(0xCA, pl1, 0x0A));
		check_op(tag, m, base + 4, op_ec88(0xCB, pl2, 0x00));
	}
}

static void check_no_fsl(const char *tag, const struct mock *m, int from,
			 int count)
{
	int i;
	for (i = from; i < from + count && i < m->calls; i++) {
		if (m->log[i].kind == PANASONIC_EC_OP_FSL) {
			fprintf(stderr, "FAIL: %s unexpected FSL op[%d]\n",
				tag, i);
			failures++;
		}
	}
}

static void check_no_bad_pl(const char *tag, const struct mock *m)
{
	int i;
	for (i = 0; i < m->calls; i++) {
		if (m->log[i].kind != PANASONIC_EC_OP_EC88)
			continue;
		if (m->log[i].reg != 0xCA && m->log[i].reg != 0xCB)
			continue;
		if (m->log[i].lo == 0 || m->log[i].lo == 0xFF) {
			fprintf(stderr, "FAIL: %s bad PL value op[%d]\n",
				tag, i);
			failures++;
		}
		if (m->log[i].reg == 0xCA && m->log[i].hi != 0x0A) {
			fprintf(stderr, "FAIL: %s EPLT op[%d]\n", tag, i);
			failures++;
		}
		if (m->log[i].reg == 0xCB && m->log[i].hi != 0x00) {
			fprintf(stderr, "FAIL: %s PL2 hi op[%d]\n", tag, i);
			failures++;
		}
	}
}

static void expect_reject(const char *tag, struct panasonic_ec_state *st,
			  struct mock *m, int allow, panasonic_ec_write_fn fn,
			  const char *buf, int want_ret)
{
	struct panasonic_ec_state before = *st;
	int calls_before = m->calls;
	unsigned long errors = 0;
	int ret = fn(st, allow, buf, (unsigned long)strlen(buf),
		     mock_exec, m, &errors);

	expect_int(tag, ret, want_ret);
	expect_int(tag, m->calls, calls_before);
	expect_int(tag, (int)errors, 0);
	if (memcmp(&before, st, sizeof(before)) != 0)
		fail(tag);
}

static void check_fail_state(const char *tag, const struct panasonic_ec_state *st,
			     int pl1, int pl2, int last_pl)
{
	expect_int(tag, st->ownership, PANASONIC_EC_OWNER_FIRMWARE);
	expect_int(tag, st->pwm_mode, PANASONIC_EC_PWM_FIRMWARE);
	expect_int(tag, st->curve, PANASONIC_EC_CURVE_COOL);
	expect_int(tag, st->override_pct, 0);
	expect_int(tag, st->pl_active, 0);
	expect_int(tag, st->vendor_perf, PANASONIC_EC_VENDOR_OFF);
	expect_int(tag, st->last_reason, PANASONIC_EC_REASON_ACPI_FAIL);
	expect_int(tag, st->pl1_w, pl1);
	expect_int(tag, st->pl2_w, pl2);
	expect_int(tag, st->last_pl_w, last_pl);
	expect_int(tag, (int)st->heartbeat_deadline, 0);
	expect_int(tag, st->skin_streak | st->vr_streak | st->die_streak, 0);
}

static void test_parse_and_defaults(void)
{
	struct panasonic_ec_state st;
	struct mock m;
	const char *pl_valid[] = { "3", "20", "3\n", "20\n", "10\n" };
	const int pl_valid_want[] = { 3, 20, 3, 20, 10 };
	const char *pl_bad[] = {
		"0", "0\n", "0xFF", "0xff", "255", "255\n", "2", "21",
		"-1", "+3", "3x", "3.0", "", "\n", "3\n\n", "3\nx",
		" 3", "3 ", "18446744073709551616",
		"999999999999999999999999999999"
	};
	const char *vendor_bad[] = {
		"ON", "ON\n", "Off", "Off\n", "on\n\n", "off\n\n",
		"onx", "off ", "on ", "", "\n", "1", "0", "on\r", "on\nx",
		"off-force", "off-force\n", "OFF-FORCE", "Off-Force",
		"off-force \n", "off-force\n\n", "off-forcex\n", "force-on\n"
	};
	struct {
		panasonic_ec_write_fn fn;
		const char *buf;
	} reject_pl[] = {
		{ panasonic_ec_write_pl1, "0\n" },
		{ panasonic_ec_write_pl1, "0xFF\n" },
		{ panasonic_ec_write_pl1, "255\n" },
		{ panasonic_ec_write_pl1, "2\n" },
		{ panasonic_ec_write_pl1, "21\n" },
		{ panasonic_ec_write_pl1, "abc\n" },
		{ panasonic_ec_write_pl1, "" },
		{ panasonic_ec_write_pl1, "\n" },
		{ panasonic_ec_write_pl1, "10\n\n" },
		{ panasonic_ec_write_pl1, "10x\n" },
		{ panasonic_ec_write_pl1, "18446744073709551616\n" },
		{ panasonic_ec_write_pl2, "0\n" },
		{ panasonic_ec_write_pl2, "0xFF\n" },
		{ panasonic_ec_write_pl2, "255\n" },
		{ panasonic_ec_write_pl2, "2\n" },
		{ panasonic_ec_write_pl2, "21\n" },
		{ panasonic_ec_write_pl2, "abc\n" },
		{ panasonic_ec_write_pl2, "" },
		{ panasonic_ec_write_pl2, "\n" },
		{ panasonic_ec_write_pl2, "10\n\n" },
		{ panasonic_ec_write_pl2, "10x\n" },
		{ panasonic_ec_write_pl2, "18446744073709551616\n" },
		{ panasonic_ec_write_vendor_perf, "ON\n" },
		{ panasonic_ec_write_vendor_perf, "Off\n" },
		{ panasonic_ec_write_vendor_perf, "1\n" },
		{ panasonic_ec_write_vendor_perf, "0\n" },
		{ panasonic_ec_write_vendor_perf, "on\n\n" },
		{ panasonic_ec_write_vendor_perf, "onx\n" },
		{ panasonic_ec_write_vendor_perf, "" },
		{ panasonic_ec_write_vendor_perf, "\n" },
		{ panasonic_ec_write_vendor_perf, "on \n" },
		{ panasonic_ec_write_vendor_perf, "OFF-FORCE\n" },
		{ panasonic_ec_write_vendor_perf, "off-force \n" },
		{ panasonic_ec_write_vendor_perf, "off-force\n\n" },
		{ panasonic_ec_write_vendor_perf, "force-on\n" },
		{ panasonic_ec_write_vendor_perf, "off-forcex\n" },
		{ panasonic_ec_write_vendor_perf, "on-force\n" }
	};
	unsigned int i;

	reset_state(&st);
	expect_int("init pl1", st.pl1_w, 0);
	expect_int("init pl2", st.pl2_w, 0);
	expect_int("init last_pl", st.last_pl_w, 0);
	expect_int("init vendor", st.vendor_perf, PANASONIC_EC_VENDOR_OFF);
	expect_true("vendor name off",
		    strcmp(panasonic_ec_vendor_perf_name(st.vendor_perf), "off") == 0);
	expect_true("vendor name on",
		    strcmp(panasonic_ec_vendor_perf_name(PANASONIC_EC_VENDOR_ON), "on") == 0);

	for (i = 0; i < sizeof(pl_valid) / sizeof(pl_valid[0]); i++)
		expect_int("parse pl valid", panasonic_ec_parse_pl_w(
			pl_valid[i], (unsigned long)strlen(pl_valid[i])),
			pl_valid_want[i]);
	for (i = 0; i < sizeof(pl_bad) / sizeof(pl_bad[0]); i++)
		expect_int("parse pl reject", panasonic_ec_parse_pl_w(
			pl_bad[i], (unsigned long)strlen(pl_bad[i])) < 0, 1);

	expect_int("parse vendor on",
		   panasonic_ec_parse_vendor_perf("on", 2),
		   PANASONIC_EC_VENDOR_ON);
	expect_int("parse vendor on nl",
		   panasonic_ec_parse_vendor_perf("on\n", 3),
		   PANASONIC_EC_VENDOR_ON);
	expect_int("parse vendor off",
		   panasonic_ec_parse_vendor_perf("off", 3),
		   PANASONIC_EC_VENDOR_OFF);
	expect_int("parse vendor off nl",
		   panasonic_ec_parse_vendor_perf("off\n", 4),
		   PANASONIC_EC_VENDOR_OFF);
	for (i = 0; i < sizeof(vendor_bad) / sizeof(vendor_bad[0]); i++)
		expect_int("parse vendor reject", panasonic_ec_parse_vendor_perf(
			vendor_bad[i], (unsigned long)strlen(vendor_bad[i])) < 0, 1);

	memset(&m, 0, sizeof(m));
	setup_managed(&st, PANASONIC_EC_CURVE_QUIET);
	expect_reject("pl1 allow_writes=0", &st, &m, 0,
		      panasonic_ec_write_pl1, "10\n", PANASONIC_EC_RET_EPERM);
	expect_reject("pl2 allow_writes=0", &st, &m, 0,
		      panasonic_ec_write_pl2, "10\n", PANASONIC_EC_RET_EPERM);
	expect_reject("vendor allow_writes=0 on", &st, &m, 0,
		      panasonic_ec_write_vendor_perf, "on\n",
		      PANASONIC_EC_RET_EPERM);
	expect_reject("vendor allow_writes=0 off", &st, &m, 0,
		      panasonic_ec_write_vendor_perf, "off\n",
		      PANASONIC_EC_RET_EPERM);
	expect_reject("vendor allow_writes=0 off-force", &st, &m, 0,
		      panasonic_ec_write_vendor_perf, "off-force\n",
		      PANASONIC_EC_RET_EPERM);

	reset_state(&st);
	expect_reject("pl1 not managed", &st, &m, 1,
		      panasonic_ec_write_pl1, "10\n", PANASONIC_EC_RET_EPERM);
	expect_reject("pl2 not managed", &st, &m, 1,
		      panasonic_ec_write_pl2, "10\n", PANASONIC_EC_RET_EPERM);
	expect_reject("vendor not managed", &st, &m, 1,
		      panasonic_ec_write_vendor_perf, "on\n",
		      PANASONIC_EC_RET_EPERM);
	expect_reject("vendor not managed off-force", &st, &m, 1,
		      panasonic_ec_write_vendor_perf, "off-force\n",
		      PANASONIC_EC_RET_EPERM);

	setup_managed(&st, PANASONIC_EC_CURVE_QUIET);
	for (i = 0; i < sizeof(reject_pl) / sizeof(reject_pl[0]); i++)
		expect_reject("invalid value zero write", &st, &m, 1,
			      reject_pl[i].fn, reject_pl[i].buf,
			      PANASONIC_EC_RET_EINVAL);
	expect_reject("power1_cap invalid", &st, &m, 1,
		      panasonic_ec_write_power_cap, "0\n",
		      PANASONIC_EC_RET_EINVAL);
}

static void test_pl_pair_sequence(void)
{
	struct panasonic_ec_state st;
	struct mock m;
	unsigned long errors;
	int ret;

	setup_managed(&st, PANASONIC_EC_CURVE_QUIET);
	st.pwm_mode = PANASONIC_EC_PWM_MANUAL;
	st.override_pct = 50;
	memset(&m, 0, sizeof(m));
	errors = 0;
	ret = panasonic_ec_write_pl1(&st, 1, "10\n", 3, mock_exec, &m, &errors);
	expect_int("pl1 write ret", ret, 0);
	expect_int("pl1 write errors", (int)errors, 0);
	check_calls("pl1 write calls", &m, 5);
	check_pl_plan("pl1 write plan", &m, 0, PANASONIC_EC_CURVE_QUIET, 10, 10);
	check_no_fsl("pl1 write", &m, 0, m.calls);
	check_no_bad_pl("pl1 write", &m);
	expect_int("pl1 mirror pl1", st.pl1_w, 10);
	expect_int("pl1 mirror pl2", st.pl2_w, 10);
	expect_int("pl1 mirror last", st.last_pl_w, 10);
	expect_int("pl1 pl_active", st.pl_active, 1);
	expect_int("pl1 vendor off", st.vendor_perf, PANASONIC_EC_VENDOR_OFF);
	expect_int("pl1 curve kept", st.curve, PANASONIC_EC_CURVE_QUIET);
	expect_int("pl1 mode kept", st.pwm_mode, PANASONIC_EC_PWM_MANUAL);
	expect_int("pl1 override kept", st.override_pct, 50);

	memset(&m, 0, sizeof(m));
	errors = 0;
	ret = panasonic_ec_write_pl2(&st, 1, "15\n", 3, mock_exec, &m, &errors);
	expect_int("pl2 write ret", ret, 0);
	expect_int("pl2 write errors", (int)errors, 0);
	check_calls("pl2 write calls", &m, 5);
	check_pl_plan("pl2 write plan", &m, 0, PANASONIC_EC_CURVE_QUIET, 10, 15);
	check_no_fsl("pl2 write", &m, 0, m.calls);
	expect_int("pl2 keeps pl1", st.pl1_w, 10);
	expect_int("pl2 updates pl2", st.pl2_w, 15);
	expect_int("pl2 last is pl1", st.last_pl_w, 10);
	expect_int("pl2 manual kept", st.pwm_mode, PANASONIC_EC_PWM_MANUAL);
	expect_int("pl2 override kept", st.override_pct, 50);

	memset(&m, 0, sizeof(m));
	errors = 0;
	ret = panasonic_ec_write_pl1(&st, 1, "12\n", 3, mock_exec, &m, &errors);
	expect_int("pl1 update ret", ret, 0);
	check_calls("pl1 update calls", &m, 5);
	check_pl_plan("pl1 update plan", &m, 0, PANASONIC_EC_CURVE_QUIET, 12, 15);
	expect_int("pl1 update pair1", st.pl1_w, 12);
	expect_int("pl1 update pair2", st.pl2_w, 15);
	expect_int("pl1 update last", st.last_pl_w, 12);

	/* write pl2 first mirrors pl1, then pl1 independent */
	setup_managed(&st, PANASONIC_EC_CURVE_QUIET);
	memset(&m, 0, sizeof(m));
	ret = panasonic_ec_write_pl2(&st, 1, "8\n", 2, mock_exec, &m, &errors);
	expect_int("pl2 first ret", ret, 0);
	check_pl_plan("pl2 first plan", &m, 0, PANASONIC_EC_CURVE_QUIET, 8, 8);
	expect_int("pl2 first pair1", st.pl1_w, 8);
	expect_int("pl2 first pair2", st.pl2_w, 8);
	expect_int("pl2 first last", st.last_pl_w, 8);
	memset(&m, 0, sizeof(m));
	ret = panasonic_ec_write_pl1(&st, 1, "6\n", 2, mock_exec, &m, &errors);
	expect_int("pl1 after pl2 ret", ret, 0);
	check_pl_plan("pl1 after pl2 plan", &m, 0, PANASONIC_EC_CURVE_QUIET, 6, 8);
	expect_int("pl1 after pl2 pair1", st.pl1_w, 6);
	expect_int("pl1 after pl2 pair2", st.pl2_w, 8);
	expect_int("pl1 after pl2 last", st.last_pl_w, 6);

	/* bounds and old power1_cap compatibility */
	setup_managed(&st, PANASONIC_EC_CURVE_COOL);
	memset(&m, 0, sizeof(m));
	ret = panasonic_ec_write_pl1(&st, 1, "3", 1, mock_exec, &m, &errors);
	expect_int("pl1 min ret", ret, 0);
	check_pl_plan("pl1 min plan", &m, 0, PANASONIC_EC_CURVE_COOL, 3, 3);
	memset(&m, 0, sizeof(m));
	ret = panasonic_ec_write_pl2(&st, 1, "20", 2, mock_exec, &m, &errors);
	expect_int("pl2 max ret", ret, 0);
	check_pl_plan("pl2 max plan", &m, 0, PANASONIC_EC_CURVE_COOL, 3, 20);
	expect_int("bounds pair1", st.pl1_w, 3);
	expect_int("bounds pair2", st.pl2_w, 20);

	setup_managed(&st, PANASONIC_EC_CURVE_QUIET);
	st.pwm_mode = PANASONIC_EC_PWM_MANUAL;
	st.override_pct = 50;
	memset(&m, 0, sizeof(m));
	errors = 0;
	ret = panasonic_ec_write_power_cap(&st, 1, "10000000\n", 9,
					   mock_exec, &m, &errors);
	expect_int("power1_cap compat ret", ret, 0);
	expect_int("power1_cap compat errors", (int)errors, 0);
	check_calls("power1_cap compat calls", &m, 5);
	check_pl_plan("power1_cap compat plan", &m, 0,
		      PANASONIC_EC_CURVE_QUIET, 10, 10);
	check_no_fsl("power1_cap compat", &m, 0, m.calls);
	expect_int("power1_cap pair1", st.pl1_w, 10);
	expect_int("power1_cap pair2", st.pl2_w, 10);
	expect_int("power1_cap last", st.last_pl_w, 10);
	expect_int("power1_cap pl_active", st.pl_active, 1);
	expect_int("power1_cap vendor off", st.vendor_perf,
		   PANASONIC_EC_VENDOR_OFF);
	expect_int("power1_cap manual", st.pwm_mode, PANASONIC_EC_PWM_MANUAL);
	expect_int("power1_cap override", st.override_pct, 50);
}

static void test_pl_failure_injection(void)
{
	struct panasonic_ec_state st;
	struct mock m;
	unsigned long errors;
	int i, side, ret;

	for (side = 0; side < 2; side++) {
		for (i = 0; i < 5; i++) {
			reset_state(&st);
			st.ownership = PANASONIC_EC_OWNER_MANAGED;
			st.curve = PANASONIC_EC_CURVE_QUIET;
			st.pwm_mode = PANASONIC_EC_PWM_MANUAL;
			st.override_pct = 40;
			st.pl1_w = 9;
			st.pl2_w = 12;
			st.last_pl_w = 9;
			st.pl_active = 1;
			st.skin_streak = 2;
			st.vr_streak = 2;
			st.die_streak = 2;
			st.heartbeat_deadline = 999;
			memset(&m, 0, sizeof(m));
			m.fail_mask = 1ULL << i;
			errors = 0;
			if (side == 0)
				ret = panasonic_ec_write_pl1(&st, 1, "15\n", 3,
							     mock_exec, &m,
							     &errors);
			else
				ret = panasonic_ec_write_pl2(&st, 1, "15\n", 3,
							     mock_exec, &m,
							     &errors);
			expect_int("pl fail ret", ret, PANASONIC_EC_RET_EIO);
			expect_int("pl fail errors", (int)errors, 1);
			expect_int("pl fail calls", m.calls, i + 1 + 4);
			check_handback("pl fail fallback", &m, i + 1);
			check_fail_state("pl fail state", &st, 9, 12, 9);
		}
	}

	/* power1_cap keeps declared pair on failure */
	reset_state(&st);
	st.ownership = PANASONIC_EC_OWNER_MANAGED;
	st.curve = PANASONIC_EC_CURVE_COOL;
	st.pl1_w = 9;
	st.pl2_w = 12;
	st.last_pl_w = 9;
	st.pl_active = 1;
	memset(&m, 0, sizeof(m));
	m.fail_mask = 1ULL << 0;
	errors = 0;
	ret = panasonic_ec_write_power_cap(&st, 1, "15000000\n", 9,
					   mock_exec, &m, &errors);
	expect_int("cap fail ret", ret, PANASONIC_EC_RET_EIO);
	expect_int("cap fail errors", (int)errors, 1);
	expect_int("cap fail calls", m.calls, 1 + 4);
	check_handback("cap fail fallback", &m, 1);
	check_fail_state("cap fail state", &st, 9, 12, 9);

	/* fallback failures counted; single original stop */
	reset_state(&st);
	st.ownership = PANASONIC_EC_OWNER_MANAGED;
	st.curve = PANASONIC_EC_CURVE_QUIET;
	st.pl1_w = 4;
	st.pl2_w = 5;
	st.last_pl_w = 4;
	st.pl_active = 1;
	memset(&m, 0, sizeof(m));
	m.fail_mask = (1ULL << 0) | (1ULL << 2);
	errors = 0;
	ret = panasonic_ec_write_pl1(&st, 1, "10\n", 3, mock_exec, &m, &errors);
	expect_int("pl double fail ret", ret, PANASONIC_EC_RET_EIO);
	expect_int("pl double fail errors", (int)errors, 2);
	expect_int("pl double fail calls", m.calls, 1 + 4);
	expect_int("pl double fail pair1", st.pl1_w, 4);
	expect_int("pl double fail pair2", st.pl2_w, 5);
	expect_int("pl double fail vendor", st.vendor_perf,
		   PANASONIC_EC_VENDOR_OFF);
}

static void test_vendor_sequence(void)
{
	struct panasonic_ec_state st;
	struct mock m;
	unsigned long errors;
	int i, ret;

	/* default off idempotent zero EC writes */
	setup_managed(&st, PANASONIC_EC_CURVE_QUIET);
	memset(&m, 0, sizeof(m));
	errors = 0;
	ret = panasonic_ec_write_vendor_perf(&st, 1, "off\n", 4,
					     mock_exec, &m, &errors);
	expect_int("vendor off idempotent ret", ret, 0);
	expect_int("vendor off idempotent errors", (int)errors, 0);
	check_calls("vendor off idempotent calls", &m, 0);
	expect_int("vendor off idempotent state", st.vendor_perf,
		   PANASONIC_EC_VENDOR_OFF);

	/* on idempotent zero EC writes */
	setup_vendor_on(&st);
	memset(&m, 0, sizeof(m));
	errors = 0;
	ret = panasonic_ec_write_vendor_perf(&st, 1, "on", 2,
					     mock_exec, &m, &errors);
	expect_int("vendor on idempotent ret", ret, 0);
	expect_int("vendor on idempotent errors", (int)errors, 0);
	check_calls("vendor on idempotent calls", &m, 0);
	expect_int("vendor on idempotent state", st.vendor_perf,
		   PANASONIC_EC_VENDOR_ON);

	/* on exact 4-op sequence */
	setup_managed(&st, PANASONIC_EC_CURVE_QUIET);
	st.pwm_mode = PANASONIC_EC_PWM_MANUAL;
	st.override_pct = 33;
	st.pl1_w = 10;
	st.pl2_w = 15;
	st.last_pl_w = 10;
	st.pl_active = 1;
	memset(&m, 0, sizeof(m));
	errors = 0;
	ret = panasonic_ec_write_vendor_perf(&st, 1, "on\n", 3,
					     mock_exec, &m, &errors);
	expect_int("vendor on ret", ret, 0);
	expect_int("vendor on errors", (int)errors, 0);
	check_calls("vendor on calls", &m, 4);
	check_vendor_on_plan("vendor on plan", &m, 0, PANASONIC_EC_CURVE_QUIET);
	check_no_bad_pl("vendor on", &m);
	expect_int("vendor on state", st.vendor_perf, PANASONIC_EC_VENDOR_ON);
	expect_int("vendor on mode auto", st.pwm_mode, PANASONIC_EC_PWM_AUTO);
	expect_int("vendor on override", st.override_pct, 0);
	expect_int("vendor on pl_active", st.pl_active, 0);
	expect_int("vendor on curve kept", st.curve, PANASONIC_EC_CURVE_QUIET);
	expect_int("vendor on pair1", st.pl1_w, 10);
	expect_int("vendor on pair2", st.pl2_w, 15);
	expect_int("vendor on last", st.last_pl_w, 10);

	/* off with declared pair: no Fsl, 5 ops, pair preserved */
	reset_state(&st);
	st.ownership = PANASONIC_EC_OWNER_MANAGED;
	st.vendor_perf = PANASONIC_EC_VENDOR_ON;
	st.curve = PANASONIC_EC_CURVE_QUIET;
	st.pwm_mode = PANASONIC_EC_PWM_MANUAL;
	st.override_pct = 40;
	st.pl1_w = 10;
	st.pl2_w = 15;
	st.last_pl_w = 10;
	memset(&m, 0, sizeof(m));
	errors = 0;
	ret = panasonic_ec_write_vendor_perf(&st, 1, "off\n", 4,
					     mock_exec, &m, &errors);
	expect_int("vendor off pair ret", ret, 0);
	expect_int("vendor off pair errors", (int)errors, 0);
	check_calls("vendor off pair calls", &m, 5);
	check_vendor_off_plan("vendor off pair plan", &m, 0,
			      PANASONIC_EC_CURVE_QUIET, 10, 15);
	check_no_fsl("vendor off pair", &m, 0, m.calls);
	check_no_bad_pl("vendor off pair", &m);
	expect_int("vendor off pair state", st.vendor_perf,
		   PANASONIC_EC_VENDOR_OFF);
	expect_int("vendor off pair pl_active", st.pl_active, 1);
	expect_int("vendor off pair keep1", st.pl1_w, 10);
	expect_int("vendor off pair keep2", st.pl2_w, 15);
	expect_int("vendor off pair keep last", st.last_pl_w, 10);
	expect_int("vendor off preserve manual", st.pwm_mode,
		   PANASONIC_EC_PWM_MANUAL);
	expect_int("vendor off preserve override", st.override_pct, 40);
	expect_int("vendor off preserve curve", st.curve,
		   PANASONIC_EC_CURVE_QUIET);

	/* off without pair: 3 ops, no PL, pl_active=0 */
	reset_state(&st);
	st.ownership = PANASONIC_EC_OWNER_MANAGED;
	st.vendor_perf = PANASONIC_EC_VENDOR_ON;
	st.curve = PANASONIC_EC_CURVE_COOL;
	memset(&m, 0, sizeof(m));
	errors = 0;
	ret = panasonic_ec_write_vendor_perf(&st, 1, "off", 3,
					     mock_exec, &m, &errors);
	expect_int("vendor off no pair ret", ret, 0);
	check_calls("vendor off no pair calls", &m, 3);
	check_vendor_off_plan("vendor off no pair plan", &m, 0,
			      PANASONIC_EC_CURVE_COOL, 0, 0);
	check_no_fsl("vendor off no pair", &m, 0, m.calls);
	expect_int("vendor off no pair state", st.vendor_perf,
		   PANASONIC_EC_VENDOR_OFF);
	expect_int("vendor off no pair pl_active", st.pl_active, 0);

	/* half-declared pair must not emit PL 0 */
	reset_state(&st);
	st.ownership = PANASONIC_EC_OWNER_MANAGED;
	st.vendor_perf = PANASONIC_EC_VENDOR_ON;
	st.curve = PANASONIC_EC_CURVE_COOL;
	st.pl1_w = 0;
	st.pl2_w = 5;
	memset(&m, 0, sizeof(m));
	ret = panasonic_ec_write_vendor_perf(&st, 1, "off\n", 4,
					     mock_exec, &m, &errors);
	expect_int("vendor off half pair ret", ret, 0);
	check_calls("vendor off half pair calls", &m, 3);
	check_no_bad_pl("vendor off half pair", &m);
	expect_int("vendor off half pair pl_active", st.pl_active, 0);

	/* on failure injection each op */
	for (i = 0; i < 4; i++) {
		setup_managed(&st, PANASONIC_EC_CURVE_QUIET);
		st.pwm_mode = PANASONIC_EC_PWM_MANUAL;
		st.override_pct = 33;
		st.pl1_w = 10;
		st.pl2_w = 15;
		st.last_pl_w = 10;
		st.pl_active = 1;
		st.skin_streak = 2;
		st.vr_streak = 2;
		st.die_streak = 2;
		st.heartbeat_deadline = 999;
		memset(&m, 0, sizeof(m));
		m.fail_mask = 1ULL << i;
		errors = 0;
		ret = panasonic_ec_write_vendor_perf(&st, 1, "on\n", 3,
						     mock_exec, &m, &errors);
		expect_int("vendor on fail ret", ret, PANASONIC_EC_RET_EIO);
		expect_int("vendor on fail errors", (int)errors, 1);
		expect_int("vendor on fail calls", m.calls, i + 1 + 4);
		check_handback("vendor on fail fallback", &m, i + 1);
		check_fail_state("vendor on fail state", &st, 10, 15, 10);
	}

	/* off failure injection each op (with pair) */
	for (i = 0; i < 5; i++) {
		reset_state(&st);
		st.ownership = PANASONIC_EC_OWNER_MANAGED;
		st.vendor_perf = PANASONIC_EC_VENDOR_ON;
		st.curve = PANASONIC_EC_CURVE_QUIET;
		st.pl1_w = 10;
		st.pl2_w = 15;
		st.last_pl_w = 10;
		st.skin_streak = 2;
		st.vr_streak = 2;
		st.die_streak = 2;
		st.heartbeat_deadline = 999;
		memset(&m, 0, sizeof(m));
		m.fail_mask = 1ULL << i;
		errors = 0;
		ret = panasonic_ec_write_vendor_perf(&st, 1, "off\n", 4,
						     mock_exec, &m, &errors);
		expect_int("vendor off fail ret", ret, PANASONIC_EC_RET_EIO);
		expect_int("vendor off fail errors", (int)errors, 1);
		expect_int("vendor off fail calls", m.calls, i + 1 + 4);
		check_handback("vendor off fail fallback", &m, i + 1);
		check_fail_state("vendor off fail state", &st, 10, 15, 10);
	}

	/* off failure injection without pair */
	for (i = 0; i < 3; i++) {
		reset_state(&st);
		st.ownership = PANASONIC_EC_OWNER_MANAGED;
		st.vendor_perf = PANASONIC_EC_VENDOR_ON;
		st.curve = PANASONIC_EC_CURVE_COOL;
		memset(&m, 0, sizeof(m));
		m.fail_mask = 1ULL << i;
		errors = 0;
		ret = panasonic_ec_write_vendor_perf(&st, 1, "off\n", 4,
						     mock_exec, &m, &errors);
		expect_int("vendor off nopair fail ret", ret,
			   PANASONIC_EC_RET_EIO);
		expect_int("vendor off nopair fail errors", (int)errors, 1);
		expect_int("vendor off nopair fail calls", m.calls, i + 1 + 4);
		check_handback("vendor off nopair fail fallback", &m, i + 1);
		check_fail_state("vendor off nopair fail state", &st, 0, 0, 0);
	}
}

static void test_vendor_off_force(void)
{
	struct panasonic_ec_state st;
	struct mock m;
	unsigned long errors;
	int i, ret;

	/* mirror already off, no pair: off-force still runs 3-op off plan */
	setup_managed(&st, PANASONIC_EC_CURVE_QUIET);
	expect_int("vendor off-force pre mirror", st.vendor_perf,
		   PANASONIC_EC_VENDOR_OFF);
	memset(&m, 0, sizeof(m));
	errors = 0;
	ret = panasonic_ec_write_vendor_perf(&st, 1, "off-force\n", 10,
					     mock_exec, &m, &errors);
	expect_int("vendor off-force nopair ret", ret, 0);
	expect_int("vendor off-force nopair errors", (int)errors, 0);
	check_calls("vendor off-force nopair calls", &m, 3);
	check_vendor_off_plan("vendor off-force nopair plan", &m, 0,
			      PANASONIC_EC_CURVE_QUIET, 0, 0);
	check_no_fsl("vendor off-force nopair", &m, 0, m.calls);
	check_no_bad_pl("vendor off-force nopair", &m);
	expect_int("vendor off-force nopair state", st.vendor_perf,
		   PANASONIC_EC_VENDOR_OFF);
	expect_int("vendor off-force nopair pl_active", st.pl_active, 0);
	expect_true("vendor off-force name off",
		    strcmp(panasonic_ec_vendor_perf_name(st.vendor_perf), "off") == 0);

	/* off stays idempotent zero EC writes after forced off */
	memset(&m, 0, sizeof(m));
	errors = 0;
	ret = panasonic_ec_write_vendor_perf(&st, 1, "off\n", 4,
					     mock_exec, &m, &errors);
	expect_int("vendor off after force idempotent ret", ret, 0);
	check_calls("vendor off after force idempotent calls", &m, 0);

	/* mirror off, declared pair, no trailing newline: 5-op plan */
	setup_managed(&st, PANASONIC_EC_CURVE_QUIET);
	st.vendor_perf = PANASONIC_EC_VENDOR_OFF;
	st.pwm_mode = PANASONIC_EC_PWM_MANUAL;
	st.override_pct = 40;
	st.pl1_w = 10;
	st.pl2_w = 15;
	st.last_pl_w = 10;
	memset(&m, 0, sizeof(m));
	errors = 0;
	ret = panasonic_ec_write_vendor_perf(&st, 1, "off-force", 9,
					     mock_exec, &m, &errors);
	expect_int("vendor off-force pair ret", ret, 0);
	expect_int("vendor off-force pair errors", (int)errors, 0);
	check_calls("vendor off-force pair calls", &m, 5);
	check_vendor_off_plan("vendor off-force pair plan", &m, 0,
			      PANASONIC_EC_CURVE_QUIET, 10, 15);
	check_no_fsl("vendor off-force pair", &m, 0, m.calls);
	check_no_bad_pl("vendor off-force pair", &m);
	expect_int("vendor off-force pair state", st.vendor_perf,
		   PANASONIC_EC_VENDOR_OFF);
	expect_int("vendor off-force pair pl_active", st.pl_active, 1);
	expect_int("vendor off-force pair keep1", st.pl1_w, 10);
	expect_int("vendor off-force pair keep2", st.pl2_w, 15);
	expect_int("vendor off-force pair keep last", st.last_pl_w, 10);
	expect_int("vendor off-force preserve manual", st.pwm_mode,
		   PANASONIC_EC_PWM_MANUAL);
	expect_int("vendor off-force preserve override", st.override_pct, 40);
	expect_int("vendor off-force preserve curve", st.curve,
		   PANASONIC_EC_CURVE_QUIET);

	/* half-declared pair: force still 3 ops and no PL 0 */
	reset_state(&st);
	st.ownership = PANASONIC_EC_OWNER_MANAGED;
	st.vendor_perf = PANASONIC_EC_VENDOR_OFF;
	st.curve = PANASONIC_EC_CURVE_COOL;
	st.pl1_w = 0;
	st.pl2_w = 5;
	memset(&m, 0, sizeof(m));
	errors = 0;
	ret = panasonic_ec_write_vendor_perf(&st, 1, "off-force\n", 10,
					     mock_exec, &m, &errors);
	expect_int("vendor off-force half pair ret", ret, 0);
	check_calls("vendor off-force half pair calls", &m, 3);
	check_no_bad_pl("vendor off-force half pair", &m);
	expect_int("vendor off-force half pair pl_active", st.pl_active, 0);

	/* off-force failure injection without pair follows fail-safe semantics */
	for (i = 0; i < 3; i++) {
		reset_state(&st);
		st.ownership = PANASONIC_EC_OWNER_MANAGED;
		st.vendor_perf = PANASONIC_EC_VENDOR_OFF;
		st.curve = PANASONIC_EC_CURVE_COOL;
		st.skin_streak = 2;
		st.vr_streak = 2;
		st.die_streak = 2;
		st.heartbeat_deadline = 999;
		memset(&m, 0, sizeof(m));
		m.fail_mask = 1ULL << i;
		errors = 0;
		ret = panasonic_ec_write_vendor_perf(&st, 1, "off-force\n",
						     10, mock_exec, &m,
						     &errors);
		expect_int("vendor off-force nopair fail ret", ret,
			   PANASONIC_EC_RET_EIO);
		expect_int("vendor off-force nopair fail errors", (int)errors, 1);
		expect_int("vendor off-force nopair fail calls", m.calls,
			   i + 1 + 4);
		check_handback("vendor off-force nopair fail fallback", &m,
			       i + 1);
		check_fail_state("vendor off-force nopair fail state", &st,
				 0, 0, 0);
	}

	/* off-force failure injection with pair follows fail-safe semantics */
	for (i = 0; i < 5; i++) {
		reset_state(&st);
		st.ownership = PANASONIC_EC_OWNER_MANAGED;
		st.vendor_perf = PANASONIC_EC_VENDOR_OFF;
		st.curve = PANASONIC_EC_CURVE_QUIET;
		st.pl1_w = 10;
		st.pl2_w = 15;
		st.last_pl_w = 10;
		st.skin_streak = 2;
		st.vr_streak = 2;
		st.die_streak = 2;
		st.heartbeat_deadline = 999;
		memset(&m, 0, sizeof(m));
		m.fail_mask = 1ULL << i;
		errors = 0;
		ret = panasonic_ec_write_vendor_perf(&st, 1, "off-force\n",
						     10, mock_exec, &m,
						     &errors);
		expect_int("vendor off-force pair fail ret", ret,
			   PANASONIC_EC_RET_EIO);
		expect_int("vendor off-force pair fail errors", (int)errors, 1);
		expect_int("vendor off-force pair fail calls", m.calls,
			   i + 1 + 4);
		check_handback("vendor off-force pair fail fallback", &m,
			       i + 1);
		check_fail_state("vendor off-force pair fail state", &st,
				 10, 15, 10);
	}
}

static void test_vendor_interactions(void)
{
	struct panasonic_ec_state st;
	struct mock m;
	unsigned long errors;
	int i, ret;
	const char *pwm_vals[] = { "1\n", "50\n", "100\n" };

	/* heartbeat allowed and vendor stays on */
	setup_vendor_on(&st);
	ret = panasonic_ec_write_heartbeat(&st, 1, "1\n", 2, 100, 15);
	expect_int("vendor heartbeat ret", ret, 0);
	expect_int("vendor heartbeat deadline", (int)st.heartbeat_deadline, 115);
	expect_int("vendor heartbeat stays on", st.vendor_perf,
		   PANASONIC_EC_VENDOR_ON);

	/* pwm1_enable=1 rejected with zero writes */
	setup_vendor_on(&st);
	memset(&m, 0, sizeof(m));
	expect_reject("vendor enable1", &st, &m, 1,
		      panasonic_ec_write_pwm_enable, "1\n",
		      PANASONIC_EC_RET_EPERM);
	st.pwm_mode = PANASONIC_EC_PWM_MANUAL;
	expect_reject("vendor enable1 manual", &st, &m, 1,
		      panasonic_ec_write_pwm_enable, "1\n",
		      PANASONIC_EC_RET_EPERM);

	/* pwm1=1..100 rejected with zero writes and unchanged override */
	for (i = 0; i < 3; i++) {
		setup_vendor_on(&st);
		st.pwm_mode = PANASONIC_EC_PWM_MANUAL;
		st.override_pct = 20;
		memset(&m, 0, sizeof(m));
		expect_reject("vendor pwm manual write", &st, &m, 1,
			      panasonic_ec_write_pwm, pwm_vals[i],
			      PANASONIC_EC_RET_EPERM);
		expect_int("vendor pwm override kept", st.override_pct, 20);
		expect_int("vendor pwm stays on", st.vendor_perf,
			   PANASONIC_EC_VENDOR_ON);
	}

	/* pwm1=0 allowed under vendor on: 2 ops, vendor stays on */
	setup_vendor_on(&st);
	st.pwm_mode = PANASONIC_EC_PWM_MANUAL;
	st.override_pct = 44;
	memset(&m, 0, sizeof(m));
	errors = 0;
	ret = panasonic_ec_write_pwm(&st, 1, "0\n", 2, mock_exec, &m, &errors);
	expect_int("vendor pwm0 ret", ret, 0);
	expect_int("vendor pwm0 errors", (int)errors, 0);
	check_calls("vendor pwm0 calls", &m, 2);
	check_curve_plan("vendor pwm0 plan", &m, 0, PANASONIC_EC_CURVE_QUIET);
	expect_int("vendor pwm0 override", st.override_pct, 0);
	expect_int("vendor pwm0 mode", st.pwm_mode, PANASONIC_EC_PWM_AUTO);
	expect_int("vendor pwm0 stays on", st.vendor_perf,
		   PANASONIC_EC_VENDOR_ON);
	for (i = 0; i < 2; i++) {
		setup_vendor_on(&st);
		st.pwm_mode = PANASONIC_EC_PWM_MANUAL;
		st.override_pct = 44;
		memset(&m, 0, sizeof(m));
		m.fail_mask = 1ULL << i;
		errors = 0;
		ret = panasonic_ec_write_pwm(&st, 1, "0\n", 2, mock_exec, &m,
					     &errors);
		expect_int("vendor pwm0 fail ret", ret, PANASONIC_EC_RET_EIO);
		expect_int("vendor pwm0 fail errors", (int)errors, 1);
		expect_int("vendor pwm0 fail calls", m.calls, i + 1 + 4);
		check_handback("vendor pwm0 fail fallback", &m, i + 1);
		check_fail_state("vendor pwm0 fail state", &st, 7, 9, 7);
	}

	/* pwm1_enable=2 allowed under vendor on */
	setup_vendor_on(&st);
	memset(&m, 0, sizeof(m));
	errors = 0;
	ret = panasonic_ec_write_pwm_enable(&st, 1, "2\n", 2,
					    mock_exec, &m, &errors);
	expect_int("vendor enable2 ret", ret, 0);
	expect_int("vendor enable2 errors", (int)errors, 0);
	check_calls("vendor enable2 calls", &m, 2);
	check_curve_plan("vendor enable2 plan", &m, 0,
			 PANASONIC_EC_CURVE_QUIET);
	expect_int("vendor enable2 override", st.override_pct, 0);
	expect_int("vendor enable2 mode", st.pwm_mode, PANASONIC_EC_PWM_AUTO);
	expect_int("vendor enable2 stays on", st.vendor_perf,
		   PANASONIC_EC_VENDOR_ON);
	for (i = 0; i < 2; i++) {
		setup_vendor_on(&st);
		st.override_pct = 20;
		memset(&m, 0, sizeof(m));
		m.fail_mask = 1ULL << i;
		errors = 0;
		ret = panasonic_ec_write_pwm_enable(&st, 1, "2\n", 2,
						    mock_exec, &m, &errors);
		expect_int("vendor enable2 fail ret", ret,
			   PANASONIC_EC_RET_EIO);
		expect_int("vendor enable2 fail errors", (int)errors, 1);
		expect_int("vendor enable2 fail calls", m.calls, i + 1 + 4);
		check_handback("vendor enable2 fail fallback", &m, i + 1);
		check_fail_state("vendor enable2 fail state", &st, 7, 9, 7);
	}

	/* curve write allowed under vendor on, vendor stays on */
	setup_vendor_on(&st);
	st.curve = PANASONIC_EC_CURVE_COOL;
	st.pwm_mode = PANASONIC_EC_PWM_MANUAL;
	st.override_pct = 30;
	memset(&m, 0, sizeof(m));
	errors = 0;
	ret = panasonic_ec_write_curve(&st, 1, "quiet\n", 6,
				       mock_exec, &m, &errors);
	expect_int("vendor curve ret", ret, 0);
	expect_int("vendor curve errors", (int)errors, 0);
	check_calls("vendor curve calls", &m, 2);
	check_curve_plan("vendor curve plan", &m, 0,
			 PANASONIC_EC_CURVE_QUIET);
	expect_int("vendor curve updated", st.curve, PANASONIC_EC_CURVE_QUIET);
	expect_int("vendor curve override", st.override_pct, 0);
	expect_int("vendor curve mode", st.pwm_mode, PANASONIC_EC_PWM_AUTO);
	expect_int("vendor curve stays on", st.vendor_perf,
		   PANASONIC_EC_VENDOR_ON);
	for (i = 0; i < 2; i++) {
		setup_vendor_on(&st);
		st.curve = PANASONIC_EC_CURVE_COOL;
		memset(&m, 0, sizeof(m));
		m.fail_mask = 1ULL << i;
		errors = 0;
		ret = panasonic_ec_write_curve(&st, 1, "quiet\n", 6,
					       mock_exec, &m, &errors);
		expect_int("vendor curve fail ret", ret, PANASONIC_EC_RET_EIO);
		expect_int("vendor curve fail errors", (int)errors, 1);
		expect_int("vendor curve fail calls", m.calls, i + 1 + 4);
		check_handback("vendor curve fail fallback", &m, i + 1);
		check_fail_state("vendor curve fail state", &st, 7, 9, 7);
	}
	setup_vendor_on(&st);
	memset(&m, 0, sizeof(m));
	expect_reject("vendor curve invalid", &st, &m, 1,
		      panasonic_ec_write_curve, "hot\n",
		      PANASONIC_EC_RET_EINVAL);
	expect_int("vendor curve invalid stays on", st.vendor_perf,
		   PANASONIC_EC_VENDOR_ON);

	/* PL write under vendor on auto-leaves 0xFF and turns vendor off */
	setup_vendor_on(&st);
	memset(&m, 0, sizeof(m));
	errors = 0;
	ret = panasonic_ec_write_pl1(&st, 1, "12\n", 3, mock_exec, &m, &errors);
	expect_int("vendor pl1 ret", ret, 0);
	expect_int("vendor pl1 errors", (int)errors, 0);
	check_calls("vendor pl1 calls", &m, 5);
	check_pl_plan("vendor pl1 plan", &m, 0, PANASONIC_EC_CURVE_QUIET, 12, 9);
	check_no_fsl("vendor pl1", &m, 0, m.calls);
	check_no_bad_pl("vendor pl1", &m);
	expect_int("vendor pl1 vendor off", st.vendor_perf,
		   PANASONIC_EC_VENDOR_OFF);
	expect_int("vendor pl1 pl_active", st.pl_active, 1);
	expect_int("vendor pl1 pair1", st.pl1_w, 12);
	expect_int("vendor pl1 pair2", st.pl2_w, 9);
	expect_int("vendor pl1 last", st.last_pl_w, 12);

	setup_vendor_on(&st);
	memset(&m, 0, sizeof(m));
	errors = 0;
	ret = panasonic_ec_write_pl2(&st, 1, "14\n", 3, mock_exec, &m, &errors);
	expect_int("vendor pl2 ret", ret, 0);
	check_pl_plan("vendor pl2 plan", &m, 0, PANASONIC_EC_CURVE_QUIET, 7, 14);
	expect_int("vendor pl2 vendor off", st.vendor_perf,
		   PANASONIC_EC_VENDOR_OFF);
	expect_int("vendor pl2 pair1", st.pl1_w, 7);
	expect_int("vendor pl2 pair2", st.pl2_w, 14);

	setup_vendor_on(&st);
	memset(&m, 0, sizeof(m));
	errors = 0;
	ret = panasonic_ec_write_power_cap(&st, 1, "15000000\n", 9,
					   mock_exec, &m, &errors);
	expect_int("vendor cap ret", ret, 0);
	check_calls("vendor cap calls", &m, 5);
	check_pl_plan("vendor cap plan", &m, 0, PANASONIC_EC_CURVE_QUIET, 15, 15);
	check_no_fsl("vendor cap", &m, 0, m.calls);
	expect_int("vendor cap vendor off", st.vendor_perf,
		   PANASONIC_EC_VENDOR_OFF);
	expect_int("vendor cap pl_active", st.pl_active, 1);
	expect_int("vendor cap pair1", st.pl1_w, 15);
	expect_int("vendor cap pair2", st.pl2_w, 15);

	setup_vendor_on(&st);
	memset(&m, 0, sizeof(m));
	expect_reject("vendor pl invalid", &st, &m, 1,
		      panasonic_ec_write_pl1, "0\n",
		      PANASONIC_EC_RET_EINVAL);
	expect_int("vendor pl invalid stays on", st.vendor_perf,
		   PANASONIC_EC_VENDOR_ON);

	/* PL write failure under vendor on each op */
	for (i = 0; i < 5; i++) {
		setup_vendor_on(&st);
		st.skin_streak = 2;
		st.vr_streak = 2;
		st.die_streak = 2;
		st.heartbeat_deadline = 999;
		memset(&m, 0, sizeof(m));
		m.fail_mask = 1ULL << i;
		errors = 0;
		ret = panasonic_ec_write_pl1(&st, 1, "12\n", 3, mock_exec, &m,
					     &errors);
		expect_int("vendor pl fail ret", ret, PANASONIC_EC_RET_EIO);
		expect_int("vendor pl fail errors", (int)errors, 1);
		expect_int("vendor pl fail calls", m.calls, i + 1 + 4);
		check_handback("vendor pl fail fallback", &m, i + 1);
		check_fail_state("vendor pl fail state", &st, 7, 9, 7);
	}
	for (i = 0; i < 5; i++) {
		setup_vendor_on(&st);
		memset(&m, 0, sizeof(m));
		m.fail_mask = 1ULL << i;
		errors = 0;
		ret = panasonic_ec_write_power_cap(&st, 1, "15000000\n", 9,
						   mock_exec, &m, &errors);
		expect_int("vendor cap fail ret", ret, PANASONIC_EC_RET_EIO);
		expect_int("vendor cap fail errors", (int)errors, 1);
		expect_int("vendor cap fail calls", m.calls, i + 1 + 4);
		check_handback("vendor cap fail fallback", &m, i + 1);
		check_fail_state("vendor cap fail state", &st, 7, 9, 7);
	}

	/* ownership=managed under vendor on: 4-op handback, vendor off */
	setup_vendor_on(&st);
	st.curve = PANASONIC_EC_CURVE_QUIET;
	st.pwm_mode = PANASONIC_EC_PWM_MANUAL;
	st.override_pct = 25;
	st.pl1_w = 8;
	st.pl2_w = 11;
	st.last_pl_w = 8;
	memset(&m, 0, sizeof(m));
	errors = 0;
	ret = panasonic_ec_write_ownership(&st, 1, "managed\n", 8,
					   mock_exec, &m, &errors);
	expect_int("vendor managed ret", ret, 0);
	expect_int("vendor managed errors", (int)errors, 0);
	check_calls("vendor managed calls", &m, 4);
	check_handback("vendor managed plan", &m, 0);
	expect_int("vendor managed ownership", st.ownership,
		   PANASONIC_EC_OWNER_MANAGED);
	expect_int("vendor managed vendor off", st.vendor_perf,
		   PANASONIC_EC_VENDOR_OFF);
	expect_int("vendor managed mode", st.pwm_mode, PANASONIC_EC_PWM_AUTO);
	expect_int("vendor managed curve", st.curve, PANASONIC_EC_CURVE_COOL);
	expect_int("vendor managed override", st.override_pct, 0);
	expect_int("vendor managed pl_active", st.pl_active, 0);
	expect_int("vendor managed pair1", st.pl1_w, 8);
	expect_int("vendor managed pair2", st.pl2_w, 11);
	expect_int("vendor managed last", st.last_pl_w, 8);

	/* ownership=firmware under vendor on */
	setup_vendor_on(&st);
	st.pl1_w = 8;
	st.pl2_w = 11;
	st.last_pl_w = 8;
	memset(&m, 0, sizeof(m));
	errors = 0;
	ret = panasonic_ec_write_ownership(&st, 1, "firmware\n", 9,
					   mock_exec, &m, &errors);
	expect_int("vendor firmware ret", ret, 0);
	expect_int("vendor firmware errors", (int)errors, 0);
	check_calls("vendor firmware calls", &m, 4);
	check_handback("vendor firmware plan", &m, 0);
	expect_int("vendor firmware ownership", st.ownership,
		   PANASONIC_EC_OWNER_FIRMWARE);
	expect_int("vendor firmware vendor off", st.vendor_perf,
		   PANASONIC_EC_VENDOR_OFF);
	expect_int("vendor firmware mode", st.pwm_mode,
		   PANASONIC_EC_PWM_FIRMWARE);
	expect_int("vendor firmware curve", st.curve, PANASONIC_EC_CURVE_COOL);
	expect_int("vendor firmware override", st.override_pct, 0);
	expect_int("vendor firmware pl_active", st.pl_active, 0);
	expect_int("vendor firmware pair1", st.pl1_w, 8);
	expect_int("vendor firmware pair2", st.pl2_w, 11);

	/* pwm1_enable=3 under vendor on */
	setup_vendor_on(&st);
	st.pl1_w = 8;
	st.pl2_w = 11;
	st.last_pl_w = 8;
	memset(&m, 0, sizeof(m));
	errors = 0;
	ret = panasonic_ec_write_pwm_enable(&st, 1, "3\n", 2,
					    mock_exec, &m, &errors);
	expect_int("vendor enable3 ret", ret, 0);
	expect_int("vendor enable3 errors", (int)errors, 0);
	check_calls("vendor enable3 calls", &m, 4);
	check_handback("vendor enable3 plan", &m, 0);
	expect_int("vendor enable3 ownership", st.ownership,
		   PANASONIC_EC_OWNER_FIRMWARE);
	expect_int("vendor enable3 vendor off", st.vendor_perf,
		   PANASONIC_EC_VENDOR_OFF);
	expect_int("vendor enable3 pair1", st.pl1_w, 8);
	expect_int("vendor enable3 pair2", st.pl2_w, 11);
}

static void test_lifecycle_vendor_on(void)
{
	struct panasonic_ec_state st;
	struct mock m;
	unsigned long errors;
	int ret;

	/* watchdog timeout */
	setup_vendor_on(&st);
	st.heartbeat_deadline = 500;
	st.skin_streak = 2;
	st.vr_streak = 2;
	st.die_streak = 2;
	memset(&m, 0, sizeof(m));
	errors = 0;
	panasonic_ec_watchdog_timeout_event(&st, mock_exec, &m, &errors);
	expect_int("vendor watchdog calls", m.calls, 4);
	expect_int("vendor watchdog errors", (int)errors, 0);
	check_handback("vendor watchdog fallback", &m, 0);
	expect_int("vendor watchdog state", st.ownership,
		   PANASONIC_EC_OWNER_FIRMWARE);
	expect_int("vendor watchdog vendor off", st.vendor_perf,
		   PANASONIC_EC_VENDOR_OFF);
	expect_int("vendor watchdog pl_active", st.pl_active, 0);
	expect_int("vendor watchdog pair1", st.pl1_w, 7);
	expect_int("vendor watchdog pair2", st.pl2_w, 9);
	expect_int("vendor watchdog count", (int)st.watchdog_timeouts, 1);
	expect_int("vendor watchdog reason", st.last_reason,
		   PANASONIC_EC_REASON_WATCHDOG);
	expect_int("vendor watchdog heartbeat clear", (int)st.heartbeat_deadline, 0);
	expect_int("vendor watchdog streak clear",
		   st.skin_streak | st.vr_streak | st.die_streak, 0);

	/* thermal trip */
	setup_vendor_on(&st);
	st.heartbeat_deadline = 500;
	st.skin_streak = 2;
	st.vr_streak = 2;
	st.die_streak = 2;
	memset(&m, 0, sizeof(m));
	errors = 0;
	panasonic_ec_thermal_trip(&st, mock_exec, &m, &errors);
	expect_int("vendor thermal calls", m.calls, 4);
	expect_int("vendor thermal errors", (int)errors, 0);
	check_handback("vendor thermal fallback", &m, 0);
	expect_int("vendor thermal state", st.ownership,
		   PANASONIC_EC_OWNER_FIRMWARE);
	expect_int("vendor thermal vendor off", st.vendor_perf,
		   PANASONIC_EC_VENDOR_OFF);
	expect_int("vendor thermal pair1", st.pl1_w, 7);
	expect_int("vendor thermal pair2", st.pl2_w, 9);
	expect_int("vendor thermal count", (int)st.thermal_trips, 1);
	expect_int("vendor thermal reason", st.last_reason,
		   PANASONIC_EC_REASON_THERMAL);
	expect_int("vendor thermal heartbeat clear", (int)st.heartbeat_deadline, 0);

	/* suspend enter */
	setup_vendor_on(&st);
	st.heartbeat_deadline = 500;
	st.skin_streak = 2;
	st.vr_streak = 2;
	st.die_streak = 2;
	memset(&m, 0, sizeof(m));
	errors = 0;
	panasonic_ec_suspend_enter(&st, mock_exec, &m, &errors);
	expect_int("vendor suspend calls", m.calls, 4);
	expect_int("vendor suspend errors", (int)errors, 0);
	check_handback("vendor suspend fallback", &m, 0);
	expect_int("vendor suspend state", st.ownership,
		   PANASONIC_EC_OWNER_FIRMWARE);
	expect_int("vendor suspend vendor off", st.vendor_perf,
		   PANASONIC_EC_VENDOR_OFF);
	expect_int("vendor suspend pair1", st.pl1_w, 7);
	expect_int("vendor suspend pair2", st.pl2_w, 9);
	expect_int("vendor suspend reason", st.last_reason,
		   PANASONIC_EC_REASON_SUSPEND);
	expect_int("vendor suspend heartbeat clear", (int)st.heartbeat_deadline, 0);

	/* vendor-on suspend fallback failure: first op fails; one error counted,
	 * all four fallback ops still attempted once in original order.
	 */
	setup_vendor_on(&st);
	st.heartbeat_deadline = 500;
	st.skin_streak = 2;
	st.vr_streak = 2;
	st.die_streak = 2;
	memset(&m, 0, sizeof(m));
	m.fail_mask = 1ULL << 0;
	errors = 0;
	panasonic_ec_suspend_enter(&st, mock_exec, &m, &errors);
	expect_int("vendor suspend fail0 calls", m.calls, 4);
	expect_int("vendor suspend fail0 errors", (int)errors, 1);
	check_handback("vendor suspend fail0 fallback", &m, 0);
	expect_int("vendor suspend fail0 state", st.ownership,
		   PANASONIC_EC_OWNER_FIRMWARE);
	expect_int("vendor suspend fail0 mode", st.pwm_mode,
		   PANASONIC_EC_PWM_FIRMWARE);
	expect_int("vendor suspend fail0 curve", st.curve,
		   PANASONIC_EC_CURVE_COOL);
	expect_int("vendor suspend fail0 override", st.override_pct, 0);
	expect_int("vendor suspend fail0 pl_active", st.pl_active, 0);
	expect_int("vendor suspend fail0 vendor off", st.vendor_perf,
		   PANASONIC_EC_VENDOR_OFF);
	expect_int("vendor suspend fail0 pair1", st.pl1_w, 7);
	expect_int("vendor suspend fail0 pair2", st.pl2_w, 9);
	expect_int("vendor suspend fail0 reason", st.last_reason,
		   PANASONIC_EC_REASON_SUSPEND);
	expect_int("vendor suspend fail0 heartbeat clear",
		   (int)st.heartbeat_deadline, 0);
	expect_int("vendor suspend fail0 streak clear",
		   st.skin_streak | st.vr_streak | st.die_streak, 0);

	/* vendor-on suspend fallback with multiple failed ops: each failed op
	 * counted once, exact four-op order, no retry/recursion.
	 */
	setup_vendor_on(&st);
	st.heartbeat_deadline = 500;
	st.skin_streak = 2;
	st.vr_streak = 2;
	st.die_streak = 2;
	memset(&m, 0, sizeof(m));
	m.fail_mask = (1ULL << 1) | (1ULL << 3);
	errors = 0;
	panasonic_ec_suspend_enter(&st, mock_exec, &m, &errors);
	expect_int("vendor suspend failmulti calls", m.calls, 4);
	expect_int("vendor suspend failmulti errors", (int)errors, 2);
	check_handback("vendor suspend failmulti fallback", &m, 0);
	expect_int("vendor suspend failmulti state", st.ownership,
		   PANASONIC_EC_OWNER_FIRMWARE);
	expect_int("vendor suspend failmulti vendor off", st.vendor_perf,
		   PANASONIC_EC_VENDOR_OFF);
	expect_int("vendor suspend failmulti pair1", st.pl1_w, 7);
	expect_int("vendor suspend failmulti pair2", st.pl2_w, 9);
	expect_int("vendor suspend failmulti reason", st.last_reason,
		   PANASONIC_EC_REASON_SUSPEND);
	expect_int("vendor suspend failmulti heartbeat clear",
		   (int)st.heartbeat_deadline, 0);

	/* resume state forces firmware and vendor off, zero EC writes */
	setup_vendor_on(&st);
	st.heartbeat_deadline = 500;
	st.skin_streak = 2;
	st.vr_streak = 2;
	st.die_streak = 2;
	memset(&m, 0, sizeof(m));
	panasonic_ec_resume_state(&st);
	expect_int("vendor resume calls", m.calls, 0);
	expect_int("vendor resume state", st.ownership,
		   PANASONIC_EC_OWNER_FIRMWARE);
	expect_int("vendor resume vendor off", st.vendor_perf,
		   PANASONIC_EC_VENDOR_OFF);
	expect_int("vendor resume pl_active", st.pl_active, 0);
	expect_int("vendor resume pair1", st.pl1_w, 7);
	expect_int("vendor resume pair2", st.pl2_w, 9);
	expect_int("vendor resume reason", st.last_reason,
		   PANASONIC_EC_REASON_RESUME);
	expect_int("vendor resume heartbeat clear", (int)st.heartbeat_deadline, 0);

	/* reboot event */
	setup_vendor_on(&st);
	st.heartbeat_deadline = 500;
	st.skin_streak = 2;
	st.vr_streak = 2;
	st.die_streak = 2;
	memset(&m, 0, sizeof(m));
	errors = 0;
	panasonic_ec_reboot_event(&st, mock_exec, &m, &errors);
	expect_int("vendor reboot calls", m.calls, 4);
	expect_int("vendor reboot errors", (int)errors, 0);
	check_handback("vendor reboot fallback", &m, 0);
	expect_int("vendor reboot state", st.ownership,
		   PANASONIC_EC_OWNER_FIRMWARE);
	expect_int("vendor reboot vendor off", st.vendor_perf,
		   PANASONIC_EC_VENDOR_OFF);
	expect_int("vendor reboot pair1", st.pl1_w, 7);
	expect_int("vendor reboot pair2", st.pl2_w, 9);
	expect_int("vendor reboot reason", st.last_reason,
		   PANASONIC_EC_REASON_REBOOT);

	/* exit handback once only */
	setup_vendor_on(&st);
	st.heartbeat_deadline = 500;
	st.skin_streak = 2;
	st.vr_streak = 2;
	st.die_streak = 2;
	memset(&m, 0, sizeof(m));
	errors = 0;
	panasonic_ec_exit_handback(&st, 1, mock_exec, &m, &errors);
	expect_int("vendor exit calls", m.calls, 4);
	expect_int("vendor exit errors", (int)errors, 0);
	check_handback("vendor exit fallback", &m, 0);
	expect_int("vendor exit state", st.ownership,
		   PANASONIC_EC_OWNER_FIRMWARE);
	expect_int("vendor exit vendor off", st.vendor_perf,
		   PANASONIC_EC_VENDOR_OFF);
	expect_int("vendor exit pair1", st.pl1_w, 7);
	expect_int("vendor exit pair2", st.pl2_w, 9);
	ret = 0;
	(void)ret;
	panasonic_ec_exit_handback(&st, 1, mock_exec, &m, &errors);
	expect_int("vendor exit second zero write", m.calls, 4);

	/* lifecycle failure counts and still leaves 0xFF path */
	setup_vendor_on(&st);
	memset(&m, 0, sizeof(m));
	m.fail_mask = (1ULL << 0) | (1ULL << 3);
	errors = 0;
	panasonic_ec_watchdog_timeout_event(&st, mock_exec, &m, &errors);
	expect_int("vendor watchdog fail calls", m.calls, 4);
	expect_int("vendor watchdog fail errors", (int)errors, 2);
	expect_int("vendor watchdog fail vendor off", st.vendor_perf,
		   PANASONIC_EC_VENDOR_OFF);
	expect_int("vendor watchdog fail pair1", st.pl1_w, 7);
	expect_int("vendor watchdog fail pair2", st.pl2_w, 9);
}

int main(void)
{
	test_parse_and_defaults();
	test_pl_pair_sequence();
	test_pl_failure_injection();
	test_vendor_sequence();
	test_vendor_off_force();
	test_vendor_interactions();
	test_lifecycle_vendor_on();
	if (failures) {
		fprintf(stderr, "panasonic-ec P1 selftest: %d failure(s)\n",
			failures);
		return 1;
	}
	printf("panasonic-ec P1 selftest: OK\n");
	return 0;
}
