#include <stdio.h>
#include <string.h>

#include "panasonic-ec-core.h"

#define MAX_LOG 64

struct mock {
	struct panasonic_ec_op log[MAX_LOG];
	int calls;
	unsigned long long fail_mask;
};

static int failures;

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
	struct panasonic_ec_op op = {
		PANASONIC_EC_OP_EC88, PANASONIC_EC_EC88_CMD_B5, reg, lo, hi
	};

	return op;
}

static int op_eq(const struct panasonic_ec_op *a,
		 const struct panasonic_ec_op *b)
{
	return a->kind == b->kind && a->arg == b->arg &&
	       a->reg == b->reg && a->lo == b->lo && a->hi == b->hi;
}

static void fail(const char *msg)
{
	fprintf(stderr, "FAIL: %s\n", msg);
	failures++;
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
			"FAIL: %s op[%d] got kind=%d arg=%d reg=%d lo=%d hi=%d, "
			"want kind=%d arg=%d reg=%d lo=%d hi=%d\n",
			tag, idx, m->log[idx].kind, m->log[idx].arg,
			m->log[idx].reg, m->log[idx].lo, m->log[idx].hi,
			want.kind, want.arg, want.reg, want.lo, want.hi);
		failures++;
	}
}

static void check_calls(const char *tag, const struct mock *m, int want)
{
	if (m->calls != want) {
		fprintf(stderr, "FAIL: %s calls=%d want=%d\n",
			tag, m->calls, want);
		failures++;
	}
}

static void check_byte(const char *tag, unsigned long long raw, int want)
{
	if ((int)raw != want) {
		fprintf(stderr, "FAIL: %s got %llu want %d\n",
			tag, raw, want);
		failures++;
	}
}

static void expect_write_fail_unchanged(const char *tag,
					struct panasonic_ec_state *st,
					struct mock *m, int allow,
					int (*fn)(struct panasonic_ec_state *,
						  int, const char *,
						  unsigned long,
						  panasonic_ec_exec_fn,
						  void *, unsigned long *),
					const char *buf, int want_ret)
{
	struct panasonic_ec_state before = *st;
	int calls_before = m->calls;
	unsigned long errors = 0;
	int ret = fn(st, allow, buf, (unsigned long)strlen(buf),
		     mock_exec, m, &errors);

	if (ret != want_ret) {
		fprintf(stderr, "FAIL: %s ret=%d want=%d\n",
			tag, ret, want_ret);
		failures++;
	}
	if (m->calls != calls_before) {
		fprintf(stderr, "FAIL: %s wrote during rejection (calls %d->%d)\n",
			tag, calls_before, m->calls);
		failures++;
	}
	if (errors != 0)
		fail("rejection must not count errors");
	if (memcmp(&before, st, sizeof(before)) != 0)
		fail("rejection must not change state");
}

static void test_dmi_and_ec50(void)
{
	long mv = 0;

	if (!panasonic_ec_dmi_allowed("CFSV1") ||
	    !panasonic_ec_dmi_allowed("CFSV1-2"))
		fail("DMI CFSV1* must be accepted");
	if (panasonic_ec_dmi_allowed("CFSV2-1") ||
	    panasonic_ec_dmi_allowed("XCFSV1-2") ||
	    panasonic_ec_dmi_allowed("") ||
	    panasonic_ec_dmi_allowed(NULL))
		fail("DMI non-CFSV1* must be rejected");

	if (panasonic_ec_decode_ec50(0xFFFFULL, &mv) == 0 ||
	    panasonic_ec_decode_ec50(0x1088ULL, &mv) == 0)
		fail("EC50 sentinel/range must be invalid");
	if (panasonic_ec_decode_ec50(0x0AACULL, &mv) != 0 || mv != 50)
		fail("EC50 0x0AAC must decode to 50 mC");
	if (panasonic_ec_decode_ec50(0x0AABULL, &mv) != 0 || mv != 10050)
		fail("EC50 low substitution must decode to 10050 mC");
}

static void test_locked_mode(void)
{
	struct panasonic_ec_state st;
	struct mock m = { 0 };
	unsigned long errors = 0;
	int vals[] = { 0, 1, 2, 3, 4 };

	panasonic_ec_state_init(&st);
	memset(&m, 0, sizeof(m));
	expect_write_fail_unchanged("locked ownership",
				    &st, &m, 0,
				    panasonic_ec_write_ownership,
				    "managed\n", PANASONIC_EC_RET_EPERM);
	expect_write_fail_unchanged("locked ownership invalid",
				    &st, &m, 0,
				    panasonic_ec_write_ownership,
				    "garbage\n", PANASONIC_EC_RET_EPERM);
	expect_write_fail_unchanged("locked pwm_enable",
				    &st, &m, 0,
				    panasonic_ec_write_pwm_enable,
				    "1\n", PANASONIC_EC_RET_EPERM);
	expect_write_fail_unchanged("locked pwm",
				    &st, &m, 0,
				    panasonic_ec_write_pwm,
				    "50\n", PANASONIC_EC_RET_EPERM);
	expect_write_fail_unchanged("locked power",
				    &st, &m, 0,
				    panasonic_ec_write_power_cap,
				    "10000000\n", PANASONIC_EC_RET_EPERM);
	expect_write_fail_unchanged("locked curve",
				    &st, &m, 0,
				    panasonic_ec_write_curve,
				    "quiet\n", PANASONIC_EC_RET_EPERM);
	(void)errors;
	(void)vals;
}

static void test_pl_validation_and_sequence(void)
{
	struct panasonic_ec_state st;
	struct mock m;
	unsigned long errors;
	char buf[32];
	int i, ret;
	unsigned long long uw = 0;

	if (panasonic_ec_parse_pl_uw("0", 1) >= 0 ||
	    panasonic_ec_parse_pl_uw("2999999", 7) >= 0 ||
	    panasonic_ec_parse_pl_uw("20000001", 8) >= 0 ||
	    panasonic_ec_parse_pl_uw("3500000", 7) >= 0 ||
	    panasonic_ec_parse_pl_uw("-3000000", 8) >= 0 ||
	    panasonic_ec_parse_pl_uw("3000000x", 8) >= 0)
		fail("PL invalid input accepted");
	if (panasonic_ec_parse_pl_uw("3000000", 7) != 3 ||
	    panasonic_ec_parse_pl_uw("20000000", 8) != 20)
		fail("PL boundary integer watts rejected");
	if (panasonic_ec_parse_u64("18446744073709551616", 20, &uw) == 0)
		fail("PL integer overflow accepted");

	panasonic_ec_state_init(&st);
	st.ownership = PANASONIC_EC_OWNER_MANAGED;
	memset(&m, 0, sizeof(m));
	expect_write_fail_unchanged("PL 0 rejected",
				    &st, &m, 1,
				    panasonic_ec_write_power_cap,
				    "0\n", PANASONIC_EC_RET_EINVAL);
	expect_write_fail_unchanged("PL 2999999 rejected",
				    &st, &m, 1,
				    panasonic_ec_write_power_cap,
				    "2999999\n", PANASONIC_EC_RET_EINVAL);
	expect_write_fail_unchanged("PL 20000001 rejected",
				    &st, &m, 1,
				    panasonic_ec_write_power_cap,
				    "20000001\n", PANASONIC_EC_RET_EINVAL);
	expect_write_fail_unchanged("PL 3500000 rejected",
				    &st, &m, 1,
				    panasonic_ec_write_power_cap,
				    "3500000\n", PANASONIC_EC_RET_EINVAL);

	for (i = PANASONIC_EC_PL_MIN_W; i <= PANASONIC_EC_PL_MAX_W; i++) {
		snprintf(buf, sizeof(buf), "%d000000\n", i);
		panasonic_ec_state_init(&st);
		st.ownership = PANASONIC_EC_OWNER_MANAGED;
		st.pwm_mode = PANASONIC_EC_PWM_MANUAL;
		st.curve = PANASONIC_EC_CURVE_QUIET;
		st.override_pct = 50;
		memset(&m, 0, sizeof(m));
		errors = 0;
		ret = panasonic_ec_write_power_cap(
			&st, 1, buf, (unsigned long)strlen(buf),
			mock_exec, &m, &errors);
		if (ret != 0 || errors != 0)
			fail("valid PL write failed");
		check_calls("PL sequence", &m, 5);
		check_op("PL 0", &m, 0, op_sefm(0));
		check_op("PL 1", &m, 1, op_sepl(1));
		check_op("PL 2", &m, 2, op_ec88(0x79, 0x05, 0));
		check_op("PL 3", &m, 3, op_ec88(0xCA, i, 0x0A));
		check_op("PL 4", &m, 4, op_ec88(0xCB, i, 0x00));
		for (int k = 0; k < m.calls; k++) {
			if (m.log[k].kind == PANASONIC_EC_OP_FSL)
				fail("PL write must not include Fsl(0)");
			if (m.log[k].kind == PANASONIC_EC_OP_EC88 &&
			    (m.log[k].reg == 0xCA || m.log[k].reg == 0xCB) &&
			    (m.log[k].lo == 0 || m.log[k].lo == 0xFF))
				fail("PL write emitted 0/0xFF custom value");
		}
		if (st.last_pl_w != i || st.pl_active != 1 ||
		    st.override_pct != 50 ||
		    st.pwm_mode != PANASONIC_EC_PWM_MANUAL ||
		    st.curve != PANASONIC_EC_CURVE_QUIET)
			fail("PL write clobbered manual override/curve");
	}

	panasonic_ec_state_init(&st);
	st.ownership = PANASONIC_EC_OWNER_FIRMWARE;
	memset(&m, 0, sizeof(m));
	expect_write_fail_unchanged("PL requires MANAGED",
				    &st, &m, 1,
				    panasonic_ec_write_power_cap,
				    "10000000\n", PANASONIC_EC_RET_EPERM);
}

static void test_takeover_handback_curve(void)
{
	struct panasonic_ec_state st;
	struct mock m;
	unsigned long errors;
	int ret;

	/* takeover */
	panasonic_ec_state_init(&st);
	st.last_pl_w = 7;
	memset(&m, 0, sizeof(m));
	errors = 0;
	ret = panasonic_ec_write_ownership(&st, 1, "managed\n", 8,
					   mock_exec, &m, &errors);
	if (ret != 0 || errors != 0)
		fail("managed takeover failed");
	check_calls("takeover", &m, 4);
	check_op("takeover 0", &m, 0, op_fsl(0));
	check_op("takeover 1", &m, 1, op_sefm(0));
	check_op("takeover 2", &m, 2, op_sepl(1));
	check_op("takeover 3", &m, 3, op_ec88(0x79, 0x00, 0));
	if (st.ownership != PANASONIC_EC_OWNER_MANAGED ||
	    st.pwm_mode != PANASONIC_EC_PWM_AUTO ||
	    st.curve != PANASONIC_EC_CURVE_COOL ||
	    st.override_pct != 0 || st.pl_active != 0 || st.last_pl_w != 7)
		fail("takeover state wrong");

	expect_write_fail_unchanged("ownership invalid",
				    &st, &m, 1,
				    panasonic_ec_write_ownership,
				    "other\n", PANASONIC_EC_RET_EINVAL);

	/* curve quiet then cool */
	memset(&m, 0, sizeof(m));
	errors = 0;
	ret = panasonic_ec_write_curve(&st, 1, "quiet\n", 6,
				       mock_exec, &m, &errors);
	if (ret != 0 || errors != 0)
		fail("curve quiet failed");
	check_calls("quiet", &m, 2);
	check_op("quiet 0", &m, 0, op_fsl(0));
	check_op("quiet 1", &m, 1, op_ec88(0x79, 0x05, 0));
	if (st.curve != PANASONIC_EC_CURVE_QUIET ||
	    st.pwm_mode != PANASONIC_EC_PWM_AUTO ||
	    st.override_pct != 0)
		fail("curve quiet state wrong");
	memset(&m, 0, sizeof(m));
	errors = 0;
	ret = panasonic_ec_write_curve(&st, 1, "cool\n", 5,
				       mock_exec, &m, &errors);
	if (ret != 0)
		fail("curve cool failed");
	check_calls("cool", &m, 2);
	check_op("cool 0", &m, 0, op_fsl(0));
	check_op("cool 1", &m, 1, op_ec88(0x79, 0x00, 0));
	if (st.curve != PANASONIC_EC_CURVE_COOL)
		fail("curve cool state wrong");
	expect_write_fail_unchanged("curve invalid",
				    &st, &m, 1,
				    panasonic_ec_write_curve,
				    "hot\n", PANASONIC_EC_RET_EINVAL);

	/* pwm1_enable manual/auto/3 */
	st.override_pct = 42;
	memset(&m, 0, sizeof(m));
	ret = panasonic_ec_write_pwm_enable(&st, 1, "1\n", 2,
					    mock_exec, &m, NULL);
	if (ret != 0)
		fail("pwm_enable manual failed");
	check_calls("manual mode", &m, 0);
	if (st.pwm_mode != PANASONIC_EC_PWM_MANUAL ||
	    st.override_pct != 42)
		fail("manual mode state wrong");
	memset(&m, 0, sizeof(m));
	ret = panasonic_ec_write_pwm_enable(&st, 1, "2\n", 2,
					    mock_exec, &m, NULL);
	if (ret != 0)
		fail("pwm_enable auto failed");
	check_calls("auto mode", &m, 2);
	check_op("auto mode 0", &m, 0, op_fsl(0));
	check_op("auto mode 1", &m, 1, op_ec88(0x79, 0x00, 0));
	if (st.pwm_mode != PANASONIC_EC_PWM_AUTO || st.override_pct != 0)
		fail("auto mode state wrong");
	expect_write_fail_unchanged("pwm_enable 0 invalid",
				    &st, &m, 1,
				    panasonic_ec_write_pwm_enable,
				    "0\n", PANASONIC_EC_RET_EINVAL);
	expect_write_fail_unchanged("pwm_enable 4 invalid",
				    &st, &m, 1,
				    panasonic_ec_write_pwm_enable,
				    "4\n", PANASONIC_EC_RET_EINVAL);

	/* pwm1 manual boundaries/release */
	memset(&m, 0, sizeof(m));
	ret = panasonic_ec_write_pwm_enable(&st, 1, "1\n", 2,
					    mock_exec, &m, NULL);
	if (ret != 0 || st.pwm_mode != PANASONIC_EC_PWM_MANUAL)
		fail("set manual failed");
	memset(&m, 0, sizeof(m));
	ret = panasonic_ec_write_pwm(&st, 1, "50\n", 3,
				     mock_exec, &m, NULL);
	if (ret != 0)
		fail("pwm 50 failed");
	check_calls("pwm 50", &m, 1);
	check_op("pwm 50 op", &m, 0, op_fsl(50));
	if (st.override_pct != 50 || st.pwm_mode != PANASONIC_EC_PWM_MANUAL)
		fail("pwm 50 state wrong");
	memset(&m, 0, sizeof(m));
	ret = panasonic_ec_write_pwm(&st, 1, "100\n", 4,
				     mock_exec, &m, NULL);
	if (ret != 0 || st.override_pct != 100)
		fail("pwm 100 boundary failed");
	check_calls("pwm 100", &m, 1);
	check_op("pwm 100 op", &m, 0, op_fsl(100));
	expect_write_fail_unchanged("pwm 101 invalid",
				    &st, &m, 1,
				    panasonic_ec_write_pwm,
				    "101\n", PANASONIC_EC_RET_EINVAL);
	expect_write_fail_unchanged("pwm -1 invalid",
				    &st, &m, 1,
				    panasonic_ec_write_pwm,
				    "-1\n", PANASONIC_EC_RET_EINVAL);
	st.curve = PANASONIC_EC_CURVE_QUIET;
	memset(&m, 0, sizeof(m));
	ret = panasonic_ec_write_pwm(&st, 1, "0\n", 2,
				     mock_exec, &m, NULL);
	if (ret != 0)
		fail("pwm 0 release failed");
	check_calls("pwm release", &m, 2);
	check_op("pwm release 0", &m, 0, op_fsl(0));
	check_op("pwm release 1", &m, 1, op_ec88(0x79, 0x05, 0));
	if (st.override_pct != 0 || st.pwm_mode != PANASONIC_EC_PWM_AUTO)
		fail("pwm release state wrong");

	/* non-manual pwm>0 rejected with zero write */
	memset(&m, 0, sizeof(m));
	expect_write_fail_unchanged("pwm requires manual",
				    &st, &m, 1,
				    panasonic_ec_write_pwm,
				    "25\n", PANASONIC_EC_RET_EPERM);

	/* pwm1_enable=3 handback */
	st.ownership = PANASONIC_EC_OWNER_MANAGED;
	st.curve = PANASONIC_EC_CURVE_QUIET;
	st.override_pct = 30;
	st.pl_active = 1;
	st.last_pl_w = 12;
	memset(&m, 0, sizeof(m));
	ret = panasonic_ec_write_pwm_enable(&st, 1, "3\n", 2,
					    mock_exec, &m, NULL);
	if (ret != 0)
		fail("pwm_enable 3 failed");
	check_calls("handback 3", &m, 4);
	check_op("handback 3 0", &m, 0, op_fsl(0));
	check_op("handback 3 1", &m, 1, op_sefm(0));
	check_op("handback 3 2", &m, 2, op_sepl(1));
	check_op("handback 3 3", &m, 3, op_ec88(0x79, 0x00, 0));
	if (st.ownership != PANASONIC_EC_OWNER_FIRMWARE ||
	    st.pwm_mode != PANASONIC_EC_PWM_FIRMWARE ||
	    st.curve != PANASONIC_EC_CURVE_COOL ||
	    st.override_pct != 0 || st.pl_active != 0 || st.last_pl_w != 12)
		fail("firmware handback state wrong");
	expect_write_fail_unchanged("pwm_enable manual requires MANAGED",
				    &st, &m, 1,
				    panasonic_ec_write_pwm_enable,
				    "1\n", PANASONIC_EC_RET_EPERM);
	expect_write_fail_unchanged("curve requires MANAGED",
				    &st, &m, 1,
				    panasonic_ec_write_curve,
				    "quiet\n", PANASONIC_EC_RET_EPERM);
	expect_write_fail_unchanged("pwm requires MANAGED",
				    &st, &m, 1,
				    panasonic_ec_write_pwm,
				    "0\n", PANASONIC_EC_RET_EPERM);
}

static void test_failure_fallback(void)
{
	struct panasonic_ec_state st;
	struct mock m;
	unsigned long errors;
	int i, ret;
	char buf[32];

	for (i = 0; i < 5; i++) {
		panasonic_ec_state_init(&st);
		st.ownership = PANASONIC_EC_OWNER_MANAGED;
		st.pwm_mode = PANASONIC_EC_PWM_MANUAL;
		st.curve = PANASONIC_EC_CURVE_QUIET;
		st.override_pct = 25;
		st.pl_active = 1;
		st.last_pl_w = 9;
		memset(&m, 0, sizeof(m));
		m.fail_mask = 1ULL << i;
		errors = 0;
		ret = panasonic_ec_write_power_cap(
			&st, 1, "10000000\n", 9, mock_exec, &m, &errors);
		if (ret != PANASONIC_EC_RET_EIO || errors != 1)
			fail("PL failure return/error count wrong");
		if (st.ownership != PANASONIC_EC_OWNER_FIRMWARE ||
		    st.pwm_mode != PANASONIC_EC_PWM_FIRMWARE ||
		    st.curve != PANASONIC_EC_CURVE_COOL ||
		    st.override_pct != 0 || st.pl_active != 0 ||
		    st.last_pl_w != 9)
			fail("PL failure fallback state wrong");
		/* original stops at failed op (i+1 calls), then 4 fallback ops */
		check_calls("PL failure calls", &m, i + 1 + 4);
		check_op("PL fallback 0", &m, i + 1, op_fsl(0));
		check_op("PL fallback 1", &m, i + 2, op_sefm(0));
		check_op("PL fallback 2", &m, i + 3, op_sepl(1));
		check_op("PL fallback 3", &m, i + 4,
			 op_ec88(0x79, 0x00, 0));
	}

	/* fallback failures are counted and attempted only once */
	panasonic_ec_state_init(&st);
	st.ownership = PANASONIC_EC_OWNER_MANAGED;
	st.curve = PANASONIC_EC_CURVE_QUIET;
	memset(&m, 0, sizeof(m));
	m.fail_mask = (1ULL << 0) | (1ULL << 1) | (1ULL << 3);
	errors = 0;
	ret = panasonic_ec_write_curve(&st, 1, "quiet\n", 6,
				       mock_exec, &m, &errors);
	if (ret != PANASONIC_EC_RET_EIO || errors != 3)
		fail("fallback failure count wrong");
	check_calls("fallback once", &m, 1 + 4);
	if (st.ownership != PANASONIC_EC_OWNER_FIRMWARE ||
	    st.pwm_mode != PANASONIC_EC_PWM_FIRMWARE ||
	    st.curve != PANASONIC_EC_CURVE_COOL)
		fail("fallback failure state wrong");

	/* exit handback only once, only unlocked+MANAGED */
	panasonic_ec_state_init(&st);
	st.ownership = PANASONIC_EC_OWNER_MANAGED;
	st.curve = PANASONIC_EC_CURVE_QUIET;
	memset(&m, 0, sizeof(m));
	errors = 0;
	panasonic_ec_exit_handback(&st, 1, mock_exec, &m, &errors);
	if (errors != 0 || m.calls != 4 ||
	    st.ownership != PANASONIC_EC_OWNER_FIRMWARE)
		fail("exit handback wrong");
	panasonic_ec_state_init(&st);
	st.ownership = PANASONIC_EC_OWNER_MANAGED;
	memset(&m, 0, sizeof(m));
	panasonic_ec_exit_handback(&st, 0, mock_exec, &m, NULL);
	check_calls("locked exit no write", &m, 0);

	/* whole write failure on ownership=managed */
	panasonic_ec_state_init(&st);
	memset(&m, 0, sizeof(m));
	m.fail_mask = 1ULL << 2;
	errors = 0;
	ret = panasonic_ec_write_ownership(&st, 1, "managed\n", 8,
					   mock_exec, &m, &errors);
	if (ret != PANASONIC_EC_RET_EIO || errors != 1)
		fail("ownership failure wrong");
	check_calls("ownership failure calls", &m, 3 + 4);
	check_op("ownership fallback 0", &m, 3, op_fsl(0));
	check_op("ownership fallback 3", &m, 6, op_ec88(0x79, 0x00, 0));

	/* pwm failure fallback */
	panasonic_ec_state_init(&st);
	st.ownership = PANASONIC_EC_OWNER_MANAGED;
	st.pwm_mode = PANASONIC_EC_PWM_MANUAL;
	memset(&m, 0, sizeof(m));
	m.fail_mask = 1ULL << 0;
	errors = 0;
	ret = panasonic_ec_write_pwm(&st, 1, "50\n", 3,
				     mock_exec, &m, &errors);
	if (ret != PANASONIC_EC_RET_EIO || errors != 1)
		fail("pwm failure wrong");
	check_calls("pwm failure calls", &m, 1 + 4);
	if (st.ownership != PANASONIC_EC_OWNER_FIRMWARE ||
	    st.override_pct != 0)
		fail("pwm failure state wrong");
	(void)buf;
	(void)check_byte;
}

static void test_unlocked_rejections_and_invariants(void)
{
	struct panasonic_ec_state st;
	struct mock m = { 0 };
	unsigned long errors = 0;
	int ret;

	panasonic_ec_state_init(&st);
	expect_write_fail_unchanged("ownership empty",
				    &st, &m, 1,
				    panasonic_ec_write_ownership,
				    "", PANASONIC_EC_RET_EINVAL);
	expect_write_fail_unchanged("ownership extra",
				    &st, &m, 1,
				    panasonic_ec_write_ownership,
				    "managedx\n", PANASONIC_EC_RET_EINVAL);
	expect_write_fail_unchanged("ownership double newline",
				    &st, &m, 1,
				    panasonic_ec_write_ownership,
				    "managed\n\n", PANASONIC_EC_RET_EINVAL);
	expect_write_fail_unchanged("pwm_enable empty",
				    &st, &m, 1,
				    panasonic_ec_write_pwm_enable,
				    "\n", PANASONIC_EC_RET_EINVAL);
	expect_write_fail_unchanged("pwm negative",
				    &st, &m, 1,
				    panasonic_ec_write_pwm,
				    "-5\n", PANASONIC_EC_RET_EINVAL);
	expect_write_fail_unchanged("curve uppercase",
				    &st, &m, 1,
				    panasonic_ec_write_curve,
				    "Cool\n", PANASONIC_EC_RET_EINVAL);

	/* valid takeover without trailing newline */
	memset(&m, 0, sizeof(m));
	errors = 0;
	ret = panasonic_ec_write_ownership(&st, 1, "managed", 7,
					   mock_exec, &m, &errors);
	if (ret != 0 || st.ownership != PANASONIC_EC_OWNER_MANAGED)
		fail("takeover without newline failed");
	check_calls("takeover no newline", &m, 4);

	/* manual enable allowed, pwm 1 boundary allowed */
	st.pwm_mode = PANASONIC_EC_PWM_AUTO;
	memset(&m, 0, sizeof(m));
	ret = panasonic_ec_write_pwm_enable(&st, 1, "1\n", 2,
					    mock_exec, &m, NULL);
	if (ret != 0 || st.pwm_mode != PANASONIC_EC_PWM_MANUAL)
		fail("manual enable failed");
	check_calls("manual enable", &m, 0);
	memset(&m, 0, sizeof(m));
	ret = panasonic_ec_write_pwm(&st, 1, "1\n", 2,
				     mock_exec, &m, NULL);
	if (ret != 0 || st.override_pct != 1)
		fail("pwm 1 boundary failed");
	check_calls("pwm 1", &m, 1);
	check_op("pwm 1 op", &m, 0, op_fsl(1));
	(void)check_byte;
}

int main(void)
{
	test_dmi_and_ec50();
	test_locked_mode();
	test_pl_validation_and_sequence();
	test_takeover_handback_curve();
	test_failure_fallback();
	test_unlocked_rejections_and_invariants();
	if (failures) {
		fprintf(stderr, "panasonic-ec M2 selftest: %d failure(s)\n",
			failures);
		return 1;
	}
	printf("panasonic-ec M2 selftest: OK\n");
	return 0;
}
