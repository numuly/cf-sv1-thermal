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

static void expect_int(const char *tag, int got, int want)
{
	if (got != want) {
		fprintf(stderr, "FAIL: %s got %d want %d\n", tag, got, want);
		failures++;
	}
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
		fprintf(stderr, "FAIL: %s op[%d] mismatch\n", tag, idx);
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

static void test_heartbeat(void)
{
	struct panasonic_ec_state st;
	struct mock m = { 0 };
	unsigned long errors = 0;
	int ret;

	expect_int("timeout 5 valid", panasonic_ec_heartbeat_timeout_valid(5), 1);
	expect_int("timeout 15 valid", panasonic_ec_heartbeat_timeout_valid(15), 1);
	expect_int("timeout 30 valid", panasonic_ec_heartbeat_timeout_valid(30), 1);
	expect_int("timeout 4 invalid", panasonic_ec_heartbeat_timeout_valid(4), 0);
	expect_int("timeout 31 invalid", panasonic_ec_heartbeat_timeout_valid(31), 0);
	expect_int("timeout 0 invalid", panasonic_ec_heartbeat_timeout_valid(0), 0);
	expect_int("timeout -1 invalid", panasonic_ec_heartbeat_timeout_valid(-1), 0);

	panasonic_ec_state_init(&st);
	ret = panasonic_ec_write_heartbeat(&st, 1, "1\n", 2, 100, 15);
	expect_int("heartbeat non-managed EPERM", ret, PANASONIC_EC_RET_EPERM);
	expect_int("heartbeat non-managed expired", panasonic_ec_heartbeat_expired(&st, 1000), 0);
	expect_int("heartbeat locked EPERM", panasonic_ec_write_heartbeat(&st, 0, "1\n", 2, 100, 15),
		   PANASONIC_EC_RET_EPERM);

	st.ownership = PANASONIC_EC_OWNER_MANAGED;
	panasonic_ec_heartbeat_touch(&st, 100, 15);
	expect_int("before deadline", panasonic_ec_heartbeat_expired(&st, 114), 0);
	expect_int("at deadline", panasonic_ec_heartbeat_expired(&st, 115), 1);
	ret = panasonic_ec_write_heartbeat(&st, 1, "1", 1, 120, 15);
	expect_int("heartbeat 1 no newline", ret, 0);
	expect_int("refreshed deadline not expired", panasonic_ec_heartbeat_expired(&st, 134), 0);
	expect_int("refreshed deadline expired", panasonic_ec_heartbeat_expired(&st, 135), 1);
	ret = panasonic_ec_write_heartbeat(&st, 1, "1\n", 2, 130, 15);
	expect_int("heartbeat 1 newline", ret, 0);
	expect_int("second refresh not expired", panasonic_ec_heartbeat_expired(&st, 144), 0);

	{
		unsigned long keep = st.heartbeat_deadline;
		expect_int("heartbeat 2 invalid", panasonic_ec_write_heartbeat(&st, 1, "2", 1, 500, 15),
			   PANASONIC_EC_RET_EINVAL);
		expect_int("heartbeat empty invalid", panasonic_ec_write_heartbeat(&st, 1, "", 0, 500, 15),
			   PANASONIC_EC_RET_EINVAL);
		expect_int("heartbeat double newline invalid",
			   panasonic_ec_write_heartbeat(&st, 1, "1\n\n", 3, 500, 15),
			   PANASONIC_EC_RET_EINVAL);
		expect_int("invalid heartbeat keeps deadline", (int)(st.heartbeat_deadline != keep), 0);
	}
	(void)m;
	(void)errors;
}

static void test_die_temp_validity(void)
{
	struct panasonic_ec_state st;
	int i;

	/* F-001: negative/out-of-range die samples are invalid; 0..200000 mC valid. */
	expect_int("die temp -274000 invalid",
		   panasonic_ec_die_temp_valid(-274000L), 0);
	expect_int("die temp -50000 invalid",
		   panasonic_ec_die_temp_valid(-50000L), 0);
	expect_int("die temp -1 invalid",
		   panasonic_ec_die_temp_valid(-1L), 0);
	expect_int("die temp 0 valid",
		   panasonic_ec_die_temp_valid(0L), 1);
	expect_int("die temp 25000 valid",
		   panasonic_ec_die_temp_valid(25000L), 1);
	expect_int("die temp 200000 valid",
		   panasonic_ec_die_temp_valid(200000L), 1);
	expect_int("die temp 200001 invalid",
		   panasonic_ec_die_temp_valid(200001L), 0);

	/* Invalid die source (die_valid=0): never trips, even with hot or
	 * impossible negative payload; die streak is reset, EC skin/VR remain.
	 */
	panasonic_ec_state_init(&st);
	st.die_streak = 2;
	for (i = 0; i < 5; i++)
		expect_int("invalid die negative payload no trip",
			   panasonic_ec_thermal_step(&st, 0, 0, 0, 0, 0, -50000), 0);
	expect_int("invalid die streak reset", st.die_streak, 0);
	panasonic_ec_state_init(&st);
	for (i = 0; i < 5; i++)
		expect_int("invalid die hot payload no trip",
			   panasonic_ec_thermal_step(&st, 0, 0, 0, 0, 0, 90000), 0);
	expect_int("invalid die hot streak reset", st.die_streak, 0);
	panasonic_ec_state_init(&st);
	expect_int("invalid die skin 1", panasonic_ec_thermal_step(&st, 1, 43000, 0, 0, 0, -1), 0);
	expect_int("invalid die skin 2", panasonic_ec_thermal_step(&st, 1, 43000, 0, 0, 0, -1), 0);
	expect_int("invalid die skin 3 triggers",
		   panasonic_ec_thermal_step(&st, 1, 43000, 0, 0, 0, -1), 1);
}

static void test_thermal_boundaries(void)
{
	struct panasonic_ec_state st;
	int i;

	panasonic_ec_state_init(&st);
	for (i = 0; i < 4; i++)
		expect_int("skin 42999 no trigger", panasonic_ec_thermal_step(&st, 1, 42999, 0, 0, 0, 0), 0);
	for (i = 0; i < 2; i++)
		expect_int("skin 43000 first two no trigger",
			   panasonic_ec_thermal_step(&st, 1, 43000, 0, 0, 0, 0), 0);
	expect_int("skin 43000 third triggers", panasonic_ec_thermal_step(&st, 1, 43000, 0, 0, 0, 0), 1);
	expect_int("skin streak reset after trip", st.skin_streak, 0);

	panasonic_ec_state_init(&st);
	for (i = 0; i < 4; i++)
		expect_int("vr 51999 no trigger", panasonic_ec_thermal_step(&st, 0, 0, 1, 51999, 0, 0), 0);
	expect_int("vr 52000 first", panasonic_ec_thermal_step(&st, 0, 0, 1, 52000, 0, 0), 0);
	expect_int("vr 52000 second", panasonic_ec_thermal_step(&st, 0, 0, 1, 52000, 0, 0), 0);
	expect_int("vr 52000 third", panasonic_ec_thermal_step(&st, 0, 0, 1, 52000, 0, 0), 1);

	panasonic_ec_state_init(&st);
	for (i = 0; i < 4; i++)
		expect_int("die 89999 no trigger", panasonic_ec_thermal_step(&st, 0, 0, 0, 0, 1, 89999), 0);
	expect_int("die 90000 first", panasonic_ec_thermal_step(&st, 0, 0, 0, 0, 1, 90000), 0);
	expect_int("die 90000 second", panasonic_ec_thermal_step(&st, 0, 0, 0, 0, 1, 90000), 0);
	expect_int("die 90000 third", panasonic_ec_thermal_step(&st, 0, 0, 0, 0, 1, 90000), 1);

	/* middle non-hot sample resets the streak */
	panasonic_ec_state_init(&st);
	expect_int("mixed first high", panasonic_ec_thermal_step(&st, 1, 43000, 0, 0, 0, 0), 0);
	expect_int("mixed low resets", panasonic_ec_thermal_step(&st, 1, 42999, 0, 0, 0, 0), 0);
	expect_int("mixed high 1", panasonic_ec_thermal_step(&st, 1, 43000, 0, 0, 0, 0), 0);
	expect_int("mixed high 2", panasonic_ec_thermal_step(&st, 1, 43000, 0, 0, 0, 0), 0);
	expect_int("mixed high 3 triggers", panasonic_ec_thermal_step(&st, 1, 43000, 0, 0, 0, 0), 1);

	/* die missing: EC skin/VR still trigger */
	panasonic_ec_state_init(&st);
	expect_int("die missing skin 1", panasonic_ec_thermal_step(&st, 1, 43000, 0, 0, 0, 0), 0);
	expect_int("die missing skin 2", panasonic_ec_thermal_step(&st, 1, 43000, 0, 0, 0, 0), 0);
	expect_int("die missing skin 3 triggers",
		   panasonic_ec_thermal_step(&st, 1, 43000, 0, 0, 0, 0), 1);
	expect_int("die_source degraded string",
		   strcmp(panasonic_ec_die_source_name(1), "degraded") == 0, 1);
	expect_int("die_source ok string",
		   strcmp(panasonic_ec_die_source_name(0), "ok") == 0, 1);

	/* no valid sensor never triggers */
	panasonic_ec_state_init(&st);
	for (i = 0; i < 5; i++)
		expect_int("no valid sensor", panasonic_ec_thermal_step(&st, 0, 43000, 0, 52000, 0, 90000), 0);
}

static void test_thermal_trip_and_failures(void)
{
	struct panasonic_ec_state st;
	struct mock m;
	unsigned long errors;

	panasonic_ec_state_init(&st);
	st.ownership = PANASONIC_EC_OWNER_MANAGED;
	st.pwm_mode = PANASONIC_EC_PWM_MANUAL;
	st.curve = PANASONIC_EC_CURVE_QUIET;
	st.override_pct = 60;
	st.pl_active = 1;
	st.last_pl_w = 12;
	memset(&m, 0, sizeof(m));
	errors = 0;
	panasonic_ec_thermal_trip(&st, mock_exec, &m, &errors);
	expect_int("thermal trip calls", m.calls, 4);
	check_handback("thermal trip", &m, 0);
	expect_int("thermal trip errors", (int)errors, 0);
	expect_int("thermal trip state firmware", st.ownership, PANASONIC_EC_OWNER_FIRMWARE);
	expect_int("thermal trip success confirms pending", st.handback_pending, 0);
	expect_int("thermal trip success retries", (int)st.handback_retries, 0);
	expect_int("thermal trip success wait", (int)st.handback_retry_wait, 0);
	expect_int("thermal trip override cleared", st.override_pct, 0);
	expect_int("thermal trip pl cleared", st.pl_active, 0);
	expect_int("thermal trip count", (int)st.thermal_trips, 1);
	expect_int("thermal trip reason", st.last_reason, PANASONIC_EC_REASON_THERMAL);
	expect_int("thermal trip reason string", strcmp(panasonic_ec_reason_name(st.last_reason), "thermal") == 0, 1);

	/* even when already FIRMWARE, trip forces a best-effort handback */
	panasonic_ec_state_init(&st);
	memset(&m, 0, sizeof(m));
	m.fail_mask = (1ULL << 0) | (1ULL << 2);
	errors = 0;
	panasonic_ec_thermal_trip(&st, mock_exec, &m, &errors);
	expect_int("thermal firmware handback calls", m.calls, 4);
	expect_int("thermal firmware failures counted", (int)errors, 2);
	expect_int("thermal firmware remains firmware", st.ownership, PANASONIC_EC_OWNER_FIRMWARE);
	expect_int("thermal firmware failure keeps pending", st.handback_pending, 1);
	expect_int("thermal firmware failure retries reset", (int)st.handback_retries, 0);
	expect_int("thermal firmware failure wait set",
		   (int)st.handback_retry_wait, PANASONIC_EC_HANDBACK_RETRY_WAIT);
	expect_int("thermal firmware trips", (int)st.thermal_trips, 1);
	expect_int("thermal firmware reason", st.last_reason, PANASONIC_EC_REASON_THERMAL);
}

static void test_suspend_resume_reboot_exit(void)
{
	struct panasonic_ec_state st;
	struct mock m;
	unsigned long errors;
	int ret;
	unsigned long deadline_keep;

	panasonic_ec_state_init(&st);
	st.ownership = PANASONIC_EC_OWNER_MANAGED;
	st.pwm_mode = PANASONIC_EC_PWM_MANUAL;
	st.curve = PANASONIC_EC_CURVE_QUIET;
	st.override_pct = 50;
	st.pl_active = 1;
	st.last_pl_w = 12;
	st.skin_streak = 2;
	st.vr_streak = 2;
	st.die_streak = 2;
	panasonic_ec_heartbeat_touch(&st, 100, 15);
	memset(&m, 0, sizeof(m));
	errors = 0;
	panasonic_ec_suspend_enter(&st, mock_exec, &m, &errors);
	expect_int("suspend calls", m.calls, 2);
	check_op("suspend normal op0", &m, 0, op_fsl(0));
	check_op("suspend normal op1", &m, 1, op_sepl(1));
	expect_int("suspend errors", (int)errors, 0);
	expect_int("suspend firmware", st.ownership, PANASONIC_EC_OWNER_FIRMWARE);
	expect_int("suspend mode firmware", st.pwm_mode, PANASONIC_EC_PWM_FIRMWARE);
	expect_int("suspend curve cool", st.curve, PANASONIC_EC_CURVE_COOL);
	expect_int("suspend override clear", st.override_pct, 0);
	expect_int("suspend pl clear", st.pl_active, 0);
	expect_int("suspend heartbeat clear", (int)st.heartbeat_deadline, 0);
	expect_int("suspend streak clear", st.skin_streak | st.vr_streak | st.die_streak, 0);
	expect_int("suspend reason", st.last_reason, PANASONIC_EC_REASON_SUSPEND);
	expect_int("suspend last_pl_w kept", st.last_pl_w, 12);

	/* first suspend step failure => error + complete four-op fallback */
	panasonic_ec_state_init(&st);
	st.ownership = PANASONIC_EC_OWNER_MANAGED;
	st.curve = PANASONIC_EC_CURVE_QUIET;
	st.pl_active = 1;
	st.last_pl_w = 12;
	panasonic_ec_heartbeat_touch(&st, 100, 15);
	memset(&m, 0, sizeof(m));
	m.fail_mask = 1ULL << 0;
	errors = 0;
	panasonic_ec_suspend_enter(&st, mock_exec, &m, &errors);
	expect_int("suspend fail1 calls", m.calls, 5);
	expect_int("suspend fail1 errors", (int)errors, 1);
	check_op("suspend fail1 op0", &m, 0, op_fsl(0));
	check_handback("suspend fail1 fallback", &m, 1);
	expect_int("suspend fail1 firmware", st.ownership,
		   PANASONIC_EC_OWNER_FIRMWARE);
	expect_int("suspend fail1 reason", st.last_reason,
		   PANASONIC_EC_REASON_SUSPEND);
	expect_int("suspend fail1 last_pl_w kept", st.last_pl_w, 12);
	expect_int("suspend fail1 heartbeat clear", (int)st.heartbeat_deadline, 0);
	expect_int("suspend fail1 fallback confirmed", st.handback_pending, 0);

	/* second suspend step failure => error + complete four-op fallback */
	panasonic_ec_state_init(&st);
	st.ownership = PANASONIC_EC_OWNER_MANAGED;
	st.curve = PANASONIC_EC_CURVE_QUIET;
	st.pl_active = 1;
	st.last_pl_w = 12;
	panasonic_ec_heartbeat_touch(&st, 100, 15);
	memset(&m, 0, sizeof(m));
	m.fail_mask = 1ULL << 1;
	errors = 0;
	panasonic_ec_suspend_enter(&st, mock_exec, &m, &errors);
	expect_int("suspend fail2 calls", m.calls, 6);
	expect_int("suspend fail2 errors", (int)errors, 1);
	check_op("suspend fail2 op0", &m, 0, op_fsl(0));
	check_op("suspend fail2 op1", &m, 1, op_sepl(1));
	check_handback("suspend fail2 fallback", &m, 2);
	expect_int("suspend fail2 firmware", st.ownership,
		   PANASONIC_EC_OWNER_FIRMWARE);
	expect_int("suspend fail2 reason", st.last_reason,
		   PANASONIC_EC_REASON_SUSPEND);
	expect_int("suspend fail2 last_pl_w kept", st.last_pl_w, 12);
	expect_int("suspend fail2 heartbeat clear", (int)st.heartbeat_deadline, 0);

	/* first step and fallback failure are counted separately */
	panasonic_ec_state_init(&st);
	st.ownership = PANASONIC_EC_OWNER_MANAGED;
	st.curve = PANASONIC_EC_CURVE_QUIET;
	memset(&m, 0, sizeof(m));
	m.fail_mask = (1ULL << 0) | (1ULL << 1);
	errors = 0;
	panasonic_ec_suspend_enter(&st, mock_exec, &m, &errors);
	expect_int("suspend double-fail calls", m.calls, 5);
	expect_int("suspend double-fail errors", (int)errors, 2);
	check_op("suspend double-fail op0", &m, 0, op_fsl(0));
	check_handback("suspend double-fail fallback", &m, 1);
	expect_int("suspend double-fail reason", st.last_reason,
		   PANASONIC_EC_REASON_SUSPEND);

	/* second suspend step and a fallback step fail: no recursion, each
	 * failed op is counted once, and the full four-op fallback still runs.
	 */
	panasonic_ec_state_init(&st);
	st.ownership = PANASONIC_EC_OWNER_MANAGED;
	st.curve = PANASONIC_EC_CURVE_QUIET;
	st.pl_active = 1;
	st.last_pl_w = 12;
	panasonic_ec_heartbeat_touch(&st, 100, 15);
	memset(&m, 0, sizeof(m));
	m.fail_mask = (1ULL << 1) | (1ULL << 3);
	errors = 0;
	panasonic_ec_suspend_enter(&st, mock_exec, &m, &errors);
	expect_int("suspend sepl-fail+fallback-fail calls", m.calls, 6);
	expect_int("suspend sepl-fail+fallback-fail errors", (int)errors, 2);
	check_op("suspend sepl-fail+fallback-fail op0", &m, 0, op_fsl(0));
	check_op("suspend sepl-fail+fallback-fail op1", &m, 1, op_sepl(1));
	check_handback("suspend sepl-fail+fallback-fail", &m, 2);
	expect_int("suspend sepl-fail+fallback-fail firmware", st.ownership,
		   PANASONIC_EC_OWNER_FIRMWARE);
	expect_int("suspend sepl-fail+fallback-fail reason", st.last_reason,
		   PANASONIC_EC_REASON_SUSPEND);
	expect_int("suspend sepl-fail+fallback-fail last_pl_w kept",
		   st.last_pl_w, 12);
	expect_int("suspend sepl-fail+fallback-fail heartbeat clear",
		   (int)st.heartbeat_deadline, 0);
	expect_int("suspend sepl-fail+fallback-fail pending",
		   st.handback_pending, 1);
	expect_int("suspend sepl-fail+fallback-fail wait",
		   (int)st.handback_retry_wait, PANASONIC_EC_HANDBACK_RETRY_WAIT);

	/* unknown vendor_perf value is not treated as OFF: full four-op
	 * fail-safe handback, never the suspend two-op path.
	 */
	panasonic_ec_state_init(&st);
	st.ownership = PANASONIC_EC_OWNER_MANAGED;
	st.curve = PANASONIC_EC_CURVE_QUIET;
	st.vendor_perf = 99;
	memset(&m, 0, sizeof(m));
	errors = 0;
	panasonic_ec_suspend_enter(&st, mock_exec, &m, &errors);
	expect_int("suspend unknown-vendor calls", m.calls, 4);
	expect_int("suspend unknown-vendor errors", (int)errors, 0);
	check_handback("suspend unknown-vendor fallback", &m, 0);
	expect_int("suspend unknown-vendor firmware", st.ownership,
		   PANASONIC_EC_OWNER_FIRMWARE);
	expect_int("suspend unknown-vendor vendor off", st.vendor_perf,
		   PANASONIC_EC_VENDOR_OFF);
	expect_int("suspend unknown-vendor reason", st.last_reason,
		   PANASONIC_EC_REASON_SUSPEND);

	panasonic_ec_resume_state(&st);
	expect_int("resume stays firmware", st.ownership, PANASONIC_EC_OWNER_FIRMWARE);
	expect_int("resume reason", st.last_reason, PANASONIC_EC_REASON_RESUME);
	expect_int("resume heartbeat clear", (int)st.heartbeat_deadline, 0);
	memset(&m, 0, sizeof(m));
	errors = 0;
	ret = panasonic_ec_write_curve(&st, 1, "quiet\n", 6, mock_exec, &m, &errors);
	expect_int("resume writes rejected until managed", ret, PANASONIC_EC_RET_EPERM);
	expect_int("resume rejected zero writes", m.calls, 0);

	/* suspend when already FIRMWARE must not write EC */
	panasonic_ec_state_init(&st);
	st.heartbeat_deadline = 7;
	st.skin_streak = 1;
	memset(&m, 0, sizeof(m));
	errors = 0;
	panasonic_ec_suspend_enter(&st, mock_exec, &m, &errors);
	expect_int("suspend firmware zero calls", m.calls, 0);
	expect_int("suspend firmware reason", st.last_reason, PANASONIC_EC_REASON_SUSPEND);
	expect_int("suspend firmware heartbeat clear", (int)st.heartbeat_deadline, 0);

	/* reboot managed => one handback */
	panasonic_ec_state_init(&st);
	st.ownership = PANASONIC_EC_OWNER_MANAGED;
	st.curve = PANASONIC_EC_CURVE_QUIET;
	memset(&m, 0, sizeof(m));
	errors = 0;
	panasonic_ec_reboot_event(&st, mock_exec, &m, &errors);
	expect_int("reboot calls", m.calls, 4);
	check_handback("reboot", &m, 0);
	expect_int("reboot reason", st.last_reason, PANASONIC_EC_REASON_REBOOT);
	expect_int("reboot state firmware", st.ownership, PANASONIC_EC_OWNER_FIRMWARE);

	/* watchdog timeout handback once + failure count + expired clears */
	panasonic_ec_state_init(&st);
	st.ownership = PANASONIC_EC_OWNER_MANAGED;
	panasonic_ec_heartbeat_touch(&st, 100, 15);
	expect_int("watchdog at deadline", panasonic_ec_heartbeat_expired(&st, 115), 1);
	memset(&m, 0, sizeof(m));
	m.fail_mask = (1ULL << 0) | (1ULL << 3);
	errors = 0;
	panasonic_ec_watchdog_timeout_event(&st, mock_exec, &m, &errors);
	expect_int("watchdog calls", m.calls, 4);
	check_handback("watchdog", &m, 0);
	expect_int("watchdog failures counted", (int)errors, 2);
	expect_int("watchdog count", (int)st.watchdog_timeouts, 1);
	expect_int("watchdog reason", st.last_reason, PANASONIC_EC_REASON_WATCHDOG);
	expect_int("watchdog state firmware", st.ownership, PANASONIC_EC_OWNER_FIRMWARE);
	expect_int("watchdog failures keep pending", st.handback_pending, 1);
	expect_int("watchdog failures wait", (int)st.handback_retry_wait,
		   PANASONIC_EC_HANDBACK_RETRY_WAIT);
	expect_int("watchdog not expired after handback", panasonic_ec_heartbeat_expired(&st, 200), 0);

	/* exit handback once only, failure count, second call zero writes */
	panasonic_ec_state_init(&st);
	st.ownership = PANASONIC_EC_OWNER_MANAGED;
	st.curve = PANASONIC_EC_CURVE_QUIET;
	memset(&m, 0, sizeof(m));
	m.fail_mask = (1ULL << 1);
	errors = 0;
	panasonic_ec_exit_handback(&st, 1, mock_exec, &m, &errors);
	expect_int("exit calls", m.calls, 4);
	check_handback("exit", &m, 0);
	expect_int("exit errors", (int)errors, 1);
	expect_int("exit firmware", st.ownership, PANASONIC_EC_OWNER_FIRMWARE);
	expect_int("exit failure keeps pending", st.handback_pending, 1);
	panasonic_ec_exit_handback(&st, 1, mock_exec, &m, &errors);
	expect_int("exit second call no writes", m.calls, 4);
	expect_int("exit second call keeps pending", st.handback_pending, 1);
	deadline_keep = st.heartbeat_deadline;
	expect_int("exit heartbeat cleared", (int)deadline_keep, 0);
}

static void test_aml_failure_injection(void)
{
	struct panasonic_ec_state st;
	struct mock m;
	unsigned long errors;
	int i, ret;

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
		ret = panasonic_ec_write_power_cap(&st, 1, "10000000\n", 9,
						   mock_exec, &m, &errors);
		expect_int("aml fail ret EIO", ret, PANASONIC_EC_RET_EIO);
		expect_int("aml fail single error count", (int)errors, 1);
		expect_int("aml original stops at first failure then 4 fallback",
			   m.calls, i + 1 + 4);
		check_handback("aml fail fallback", &m, i + 1);
		expect_int("aml fail firmware", st.ownership, PANASONIC_EC_OWNER_FIRMWARE);
		expect_int("aml fail fallback success clears pending", st.handback_pending, 0);
		expect_int("aml fail mode", st.pwm_mode, PANASONIC_EC_PWM_FIRMWARE);
		expect_int("aml fail curve", st.curve, PANASONIC_EC_CURVE_COOL);
		expect_int("aml fail override clear", st.override_pct, 0);
		expect_int("aml fail pl clear", st.pl_active, 0);
		expect_int("aml fail last_pl_w kept", st.last_pl_w, 9);
		expect_int("aml fail reason",
			   st.last_reason, PANASONIC_EC_REASON_ACPI_FAIL);
		expect_int("aml fail reason string",
			   strcmp(panasonic_ec_reason_name(st.last_reason), "acpi_fail") == 0, 1);
	}

	/* fallback failures are counted; no retry beyond the one fallback plan */
	panasonic_ec_state_init(&st);
	st.ownership = PANASONIC_EC_OWNER_MANAGED;
	st.curve = PANASONIC_EC_CURVE_QUIET;
	memset(&m, 0, sizeof(m));
	m.fail_mask = (1ULL << 0) | (1ULL << 1) | (1ULL << 3);
	errors = 0;
	ret = panasonic_ec_write_curve(&st, 1, "quiet\n", 6, mock_exec, &m, &errors);
	expect_int("fallback failure ret", ret, PANASONIC_EC_RET_EIO);
	expect_int("fallback failure count", (int)errors, 3);
	expect_int("fallback failure calls", m.calls, 1 + 4);
	expect_int("fallback failure reason", st.last_reason, PANASONIC_EC_REASON_ACPI_FAIL);
	expect_int("fallback failure keeps pending", st.handback_pending, 1);
	expect_int("fallback failure wait", (int)st.handback_retry_wait,
		   PANASONIC_EC_HANDBACK_RETRY_WAIT);
}

static void test_handback_pending_retry_success(void)
{
	struct panasonic_ec_state st;
	struct mock m;
	unsigned long errors;
	int i;

	/* Failed handback keeps software FIRMWARE and schedules bounded retries. */
	panasonic_ec_state_init(&st);
	st.ownership = PANASONIC_EC_OWNER_MANAGED;
	st.pwm_mode = PANASONIC_EC_PWM_MANUAL;
	st.curve = PANASONIC_EC_CURVE_QUIET;
	st.override_pct = 60;
	st.pl_active = 1;
	st.last_pl_w = 12;
	memset(&m, 0, sizeof(m));
	m.fail_mask = (1ULL << 0) | (1ULL << 2);
	errors = 0;
	panasonic_ec_thermal_trip(&st, mock_exec, &m, &errors);
	expect_int("retry setup calls", m.calls, 4);
	expect_int("retry setup errors", (int)errors, 2);
	expect_int("retry setup firmware", st.ownership,
		   PANASONIC_EC_OWNER_FIRMWARE);
	expect_int("retry setup pending", st.handback_pending, 1);
	expect_int("retry setup retries", (int)st.handback_retries, 0);
	expect_int("retry setup wait",
		   (int)st.handback_retry_wait, PANASONIC_EC_HANDBACK_RETRY_WAIT);
	expect_int("retry setup reason", st.last_reason,
		   PANASONIC_EC_REASON_THERMAL);
	expect_int("retry setup mode", st.pwm_mode, PANASONIC_EC_PWM_FIRMWARE);
	expect_int("retry setup curve", st.curve, PANASONIC_EC_CURVE_COOL);
	expect_int("retry setup override", st.override_pct, 0);
	expect_int("retry setup pl", st.pl_active, 0);
	expect_int("retry setup last_pl_w kept", st.last_pl_w, 12);

	/* Five idle ticks count down without any EC write or error count. */
	for (i = 0; i < PANASONIC_EC_HANDBACK_RETRY_WAIT; i++) {
		int before_calls = m.calls;
		errors = 0;
		panasonic_ec_handback_retry_step(&st, mock_exec, &m, &errors);
		expect_int("retry wait tick zero calls", m.calls, before_calls);
		expect_int("retry wait tick zero errors", (int)errors, 0);
		expect_int("retry wait tick decrements",
			   (int)st.handback_retry_wait,
			   PANASONIC_EC_HANDBACK_RETRY_WAIT - i - 1);
		expect_int("retry wait tick still pending", st.handback_pending, 1);
		expect_int("retry wait tick retries unchanged",
			   (int)st.handback_retries, 0);
	}

	/* Sixth call (wait already zero) executes one full four-op retry. */
	memset(&m, 0, sizeof(m));
	errors = 0;
	panasonic_ec_handback_retry_step(&st, mock_exec, &m, &errors);
	expect_int("retry due calls", m.calls, 4);
	check_handback("retry due", &m, 0);
	expect_int("retry due errors", (int)errors, 0);
	expect_int("retry due clears pending", st.handback_pending, 0);
	expect_int("retry due retries", (int)st.handback_retries, 0);
	expect_int("retry due wait", (int)st.handback_retry_wait, 0);
	expect_int("retry due keeps firmware", st.ownership,
		   PANASONIC_EC_OWNER_FIRMWARE);
	expect_int("retry due keeps reason", st.last_reason,
		   PANASONIC_EC_REASON_THERMAL);

	/* Confirmed handback means subsequent ticks never write again. */
	memset(&m, 0, sizeof(m));
	errors = 0;
	for (i = 0; i < 10; i++)
		panasonic_ec_handback_retry_step(&st, mock_exec, &m, &errors);
	expect_int("confirmed no exec", m.calls, 0);
	expect_int("confirmed errors", (int)errors, 0);
	expect_int("confirmed pending zero", st.handback_pending, 0);
	expect_int("confirmed retries zero", (int)st.handback_retries, 0);
	expect_int("confirmed wait zero", (int)st.handback_retry_wait, 0);
}

static void test_handback_retry_bounded(void)
{
	struct panasonic_ec_state st;
	struct mock m;
	unsigned long errors;
	int i, j;

	panasonic_ec_state_init(&st);
	st.ownership = PANASONIC_EC_OWNER_MANAGED;
	memset(&m, 0, sizeof(m));
	m.fail_mask = 0xFULL; /* first four ops fail */
	errors = 0;
	panasonic_ec_watchdog_timeout_event(&st, mock_exec, &m, &errors);
	expect_int("bounded initial calls", m.calls, 4);
	expect_int("bounded initial errors", (int)errors, 4);
	expect_int("bounded initial pending", st.handback_pending, 1);
	expect_int("bounded initial wait",
		   (int)st.handback_retry_wait, PANASONIC_EC_HANDBACK_RETRY_WAIT);

	for (i = 0; i < PANASONIC_EC_HANDBACK_RETRY_MAX; i++) {
		/* Countdown ticks do not write. */
		for (j = 0; j < PANASONIC_EC_HANDBACK_RETRY_WAIT; j++) {
			int before = m.calls;
			errors = 0;
			panasonic_ec_handback_retry_step(&st, mock_exec, &m,
							 &errors);
			expect_int("bounded countdown no calls", m.calls, before);
			expect_int("bounded countdown no errors", (int)errors, 0);
		}
		/* Next tick executes retry attempt; make every op fail. */
		m.fail_mask = ~0ULL;
		errors = 0;
		panasonic_ec_handback_retry_step(&st, mock_exec, &m, &errors);
		expect_int("bounded retry calls", m.calls, 4 + (i + 1) * 4);
		expect_int("bounded retry errors", (int)errors, 4);
		expect_int("bounded retry count", (int)st.handback_retries,
			   i + 1);
		expect_int("bounded retry wait reset",
			   (int)st.handback_retry_wait,
			   PANASONIC_EC_HANDBACK_RETRY_WAIT);
		expect_int("bounded retry pending kept",
			   st.handback_pending, 1);
		expect_int("bounded retry firmware kept", st.ownership,
			   PANASONIC_EC_OWNER_FIRMWARE);
	}
	expect_int("bounded hits max", (int)st.handback_retries,
		   PANASONIC_EC_HANDBACK_RETRY_MAX);

	/* At the limit the stored countdown and counters remain unchanged. */
	memset(&m, 0, sizeof(m));
	errors = 0;
	for (i = 0; i < 20; i++)
		panasonic_ec_handback_retry_step(&st, mock_exec, &m, &errors);
	expect_int("bounded max no more calls", m.calls, 0);
	expect_int("bounded max no errors", (int)errors, 0);
	expect_int("bounded max pending observable", st.handback_pending, 1);
	expect_int("bounded max retries unchanged", (int)st.handback_retries,
		   PANASONIC_EC_HANDBACK_RETRY_MAX);
	expect_int("bounded max wait unchanged", (int)st.handback_retry_wait,
		   PANASONIC_EC_HANDBACK_RETRY_WAIT);

	/* Even an already-zero countdown cannot bypass the exhausted budget. */
	st.handback_retry_wait = 0;
	panasonic_ec_handback_retry_step(&st, mock_exec, &m, &errors);
	expect_int("bounded max zero-wait no calls", m.calls, 0);
	expect_int("bounded max zero-wait no errors", (int)errors, 0);
	expect_int("bounded max zero-wait pending", st.handback_pending, 1);
	expect_int("bounded max zero-wait retries", (int)st.handback_retries,
		   PANASONIC_EC_HANDBACK_RETRY_MAX);
	expect_int("bounded max zero-wait unchanged", (int)st.handback_retry_wait, 0);
}

static void test_handback_never_failed_and_confirmation_paths(void)
{
	struct panasonic_ec_state st;
	struct mock m;
	unsigned long errors;
	int ret, i;

	/* Never failed: retry helper is a no-op across many ticks. */
	panasonic_ec_state_init(&st);
	memset(&m, 0, sizeof(m));
	errors = 0;
	for (i = 0; i < 10; i++)
		panasonic_ec_handback_retry_step(&st, mock_exec, &m, &errors);
	expect_int("never failed zero calls", m.calls, 0);
	expect_int("never failed zero errors", (int)errors, 0);
	expect_int("never failed pending", st.handback_pending, 0);
	expect_int("never failed retries", (int)st.handback_retries, 0);
	expect_int("never failed wait", (int)st.handback_retry_wait, 0);

	/* Successful fail_safe confirms and clears stale pending bookkeeping. */
	st.handback_pending = 1;
	st.handback_retries = 3;
	st.handback_retry_wait = 2;
	memset(&m, 0, sizeof(m));
	errors = 0;
	panasonic_ec_fail_safe(&st, mock_exec, &m, &errors);
	expect_int("fail_safe success calls", m.calls, 4);
	expect_int("fail_safe success errors", (int)errors, 0);
	expect_int("fail_safe success clears pending", st.handback_pending, 0);
	expect_int("fail_safe success clears retries", (int)st.handback_retries, 0);
	expect_int("fail_safe success clears wait", (int)st.handback_retry_wait, 0);

	/* write_ownership firmware confirms pending on successful handback. */
	panasonic_ec_state_init(&st);
	st.ownership = PANASONIC_EC_OWNER_MANAGED;
	st.handback_pending = 1;
	st.handback_retries = 2;
	st.handback_retry_wait = 3;
	memset(&m, 0, sizeof(m));
	errors = 0;
	ret = panasonic_ec_write_ownership(&st, 1, "firmware\n", 9,
					   mock_exec, &m, &errors);
	expect_int("ownership firmware ret", ret, 0);
	expect_int("ownership firmware confirms pending", st.handback_pending, 0);
	expect_int("ownership firmware clears retries", (int)st.handback_retries, 0);
	expect_int("ownership firmware clears wait", (int)st.handback_retry_wait, 0);

	/* write_ownership managed takeover confirms after handback. */
	panasonic_ec_state_init(&st);
	st.handback_pending = 1;
	st.handback_retries = 2;
	st.handback_retry_wait = 3;
	memset(&m, 0, sizeof(m));
	errors = 0;
	ret = panasonic_ec_write_ownership(&st, 1, "managed\n", 8,
					   mock_exec, &m, &errors);
	expect_int("ownership managed ret", ret, 0);
	expect_int("ownership managed state", st.ownership,
		   PANASONIC_EC_OWNER_MANAGED);
	expect_int("ownership managed confirms pending", st.handback_pending, 0);

	/* pwm1_enable=3 confirms pending. */
	panasonic_ec_state_init(&st);
	st.ownership = PANASONIC_EC_OWNER_MANAGED;
	st.handback_pending = 1;
	st.handback_retries = 1;
	st.handback_retry_wait = 4;
	memset(&m, 0, sizeof(m));
	errors = 0;
	ret = panasonic_ec_write_pwm_enable(&st, 1, "3\n", 2,
					    mock_exec, &m, &errors);
	expect_int("pwm enable 3 ret", ret, 0);
	expect_int("pwm enable 3 confirms pending", st.handback_pending, 0);

	/* exit_handback success confirms pending via fail_safe. */
	panasonic_ec_state_init(&st);
	st.ownership = PANASONIC_EC_OWNER_MANAGED;
	st.handback_pending = 1;
	st.handback_retries = 1;
	st.handback_retry_wait = 4;
	memset(&m, 0, sizeof(m));
	errors = 0;
	panasonic_ec_exit_handback(&st, 1, mock_exec, &m, &errors);
	expect_int("exit success calls", m.calls, 4);
	expect_int("exit success confirms pending", st.handback_pending, 0);

	/* Two-step suspend success and mark_firmware/resume must not clear
	 * an existing pending handback marker (retry remains armed).
	 */
	panasonic_ec_state_init(&st);
	st.ownership = PANASONIC_EC_OWNER_MANAGED;
	st.vendor_perf = PANASONIC_EC_VENDOR_OFF;
	st.handback_pending = 1;
	st.handback_retries = 2;
	st.handback_retry_wait = 3;
	memset(&m, 0, sizeof(m));
	errors = 0;
	panasonic_ec_suspend_enter(&st, mock_exec, &m, &errors);
	expect_int("suspend two-step calls", m.calls, 2);
	expect_int("suspend two-step keeps pending", st.handback_pending, 1);
	expect_int("suspend two-step keeps retries", (int)st.handback_retries, 2);
	expect_int("suspend two-step keeps wait", (int)st.handback_retry_wait, 3);
	panasonic_ec_resume_state(&st);
	expect_int("resume keeps pending", st.handback_pending, 1);
	expect_int("resume keeps retries", (int)st.handback_retries, 2);
	expect_int("resume keeps wait", (int)st.handback_retry_wait, 3);

	/* Non-pending FIRMWARE suspend still performs zero EC writes. */
	panasonic_ec_state_init(&st);
	memset(&m, 0, sizeof(m));
	errors = 0;
	panasonic_ec_suspend_enter(&st, mock_exec, &m, &errors);
	expect_int("non-pending firmware suspend no writes", m.calls, 0);
	expect_int("non-pending firmware suspend no pending", st.handback_pending, 0);

	/* Suspend failure: two-step failure plus failed fallback leaves
	 * pending armed so post-resume watchdog ticks can retry.
	 */
	panasonic_ec_state_init(&st);
	st.ownership = PANASONIC_EC_OWNER_MANAGED;
	st.vendor_perf = PANASONIC_EC_VENDOR_OFF;
	st.curve = PANASONIC_EC_CURVE_QUIET;
	memset(&m, 0, sizeof(m));
	m.fail_mask = (1ULL << 0) | (1ULL << 1) | (1ULL << 3);
	errors = 0;
	panasonic_ec_suspend_enter(&st, mock_exec, &m, &errors);
	expect_int("suspend fail pending", st.handback_pending, 1);
	expect_int("suspend fail retries reset", (int)st.handback_retries, 0);
	expect_int("suspend fail wait",
		   (int)st.handback_retry_wait,
		   PANASONIC_EC_HANDBACK_RETRY_WAIT);
	panasonic_ec_resume_state(&st);
	expect_int("resume after fail keeps pending", st.handback_pending, 1);
	memset(&m, 0, sizeof(m));
	errors = 0;
	for (i = 0; i < PANASONIC_EC_HANDBACK_RETRY_WAIT; i++)
		panasonic_ec_handback_retry_step(&st, mock_exec, &m, &errors);
	expect_int("post-resume countdown no calls", m.calls, 0);
	panasonic_ec_handback_retry_step(&st, mock_exec, &m, &errors);
	expect_int("post-resume retry calls", m.calls, 4);
	check_handback("post-resume retry", &m, 0);
	expect_int("post-resume retry clears pending", st.handback_pending, 0);
	expect_int("post-resume retry keeps reason", st.last_reason,
		   PANASONIC_EC_REASON_RESUME);
}

static void test_defensive_null_pointers(void)
{
	struct panasonic_ec_state st;
	struct panasonic_ec_plan plan;
	struct panasonic_ec_plan empty;
	struct mock m;
	unsigned long errors;
	int ret;

	/* fail_safe(NULL) must be a no-op: zero exec and zero error changes. */
	memset(&m, 0, sizeof(m));
	errors = 7;
	panasonic_ec_fail_safe(NULL, mock_exec, &m, &errors);
	expect_int("null fail_safe zero calls", m.calls, 0);
	expect_int("null fail_safe errors unchanged", (int)errors, 7);
	panasonic_ec_fail_safe(NULL, NULL, NULL, &errors);
	expect_int("null fail_safe null exec errors unchanged", (int)errors, 7);
	panasonic_ec_mark_firmware(NULL); /* must not crash */

	/* Non-null state with !exec still counts each failed op and arms retry. */
	panasonic_ec_state_init(&st);
	errors = 0;
	panasonic_ec_fail_safe(&st, NULL, NULL, &errors);
	expect_int("fail_safe no exec errors", (int)errors, 4);
	expect_int("fail_safe no exec pending", st.handback_pending, 1);

	/* exec_plan(st, NULL) returns -EIO with no deref/call/error/state change. */
	panasonic_ec_state_init(&st);
	st.ownership = PANASONIC_EC_OWNER_MANAGED;
	{
		struct panasonic_ec_state before = st;
		int before_calls;
		memset(&m, 0, sizeof(m));
		before_calls = m.calls;
		errors = 0;
		ret = panasonic_ec_exec_plan(&st, NULL, mock_exec, &m, &errors);
		expect_int("exec_plan null plan ret", ret, PANASONIC_EC_RET_EIO);
		expect_int("exec_plan null plan calls", m.calls, before_calls);
		expect_int("exec_plan null plan errors", (int)errors, 0);
		expect_int("exec_plan null plan state unchanged",
			   memcmp(&before, &st, sizeof(before)) == 0, 1);
	}

	/* exec_plan(NULL, NULL) returns -EIO with no side effects. */
	memset(&m, 0, sizeof(m));
	errors = 5;
	ret = panasonic_ec_exec_plan(NULL, NULL, mock_exec, &m, &errors);
	expect_int("exec_plan null both ret", ret, PANASONIC_EC_RET_EIO);
	expect_int("exec_plan null both calls", m.calls, 0);
	expect_int("exec_plan null both errors", (int)errors, 5);

	/* Empty plan returns 0 even with NULL state, zero calls/errors. */
	empty.count = 0;
	memset(&m, 0, sizeof(m));
	errors = 0;
	ret = panasonic_ec_exec_plan(NULL, &empty, mock_exec, &m, &errors);
	expect_int("exec_plan empty ret", ret, 0);
	expect_int("exec_plan empty calls", m.calls, 0);
	expect_int("exec_plan empty errors", (int)errors, 0);

	/* exec_plan(NULL, plan) success never dereferences state. */
	expect_int("null state plan build",
		   panasonic_ec_plan_handback(&plan), 0);
	memset(&m, 0, sizeof(m));
	errors = 0;
	ret = panasonic_ec_exec_plan(NULL, &plan, mock_exec, &m, &errors);
	expect_int("exec_plan null state ret", ret, 0);
	expect_int("exec_plan null state calls", m.calls, 4);
	check_handback("exec_plan null state", &m, 0);
	expect_int("exec_plan null state errors", (int)errors, 0);

	/* Failure with NULL state: fail_safe(NULL) runs safely (no fallback ops). */
	memset(&m, 0, sizeof(m));
	m.fail_mask = 1ULL << 0;
	errors = 0;
	ret = panasonic_ec_exec_plan(NULL, &plan, mock_exec, &m, &errors);
	expect_int("exec_plan null state fail ret", ret, PANASONIC_EC_RET_EIO);
	expect_int("exec_plan null state fail calls", m.calls, 1);
	expect_int("exec_plan null state fail errors", (int)errors, 1);

	/* suspend_handback(NULL) is a no-op. */
	memset(&m, 0, sizeof(m));
	errors = 9;
	panasonic_ec_suspend_handback(NULL, mock_exec, &m, &errors);
	expect_int("null suspend_handback calls", m.calls, 0);
	expect_int("null suspend_handback errors unchanged", (int)errors, 9);
}

int main(void)
{
	test_heartbeat();
	test_die_temp_validity();
	test_thermal_boundaries();
	test_thermal_trip_and_failures();
	test_suspend_resume_reboot_exit();
	test_aml_failure_injection();
	test_handback_pending_retry_success();
	test_handback_retry_bounded();
	test_handback_never_failed_and_confirmation_paths();
	test_defensive_null_pointers();
	if (failures) {
		fprintf(stderr, "panasonic-ec M3 selftest: %d failure(s)\n", failures);
		return 1;
	}
	printf("panasonic-ec M3 selftest: OK\n");
	return 0;
}
