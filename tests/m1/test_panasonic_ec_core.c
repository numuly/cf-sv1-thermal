#include <stdio.h>
#include <stdlib.h>

#include "panasonic-ec-core.h"

static int failures;

static void expect_ok(unsigned long long raw, long want)
{
	long got = -9999999;

	if (panasonic_ec_decode_ec50(raw, &got) != 0 || got != want) {
		fprintf(stderr,
			"decode_ec50(0x%llx) failed: got %ld want %ld\n",
			raw, got, want);
		failures++;
	}
}

static void expect_invalid(unsigned long long raw)
{
	long got = -9999999;

	if (panasonic_ec_decode_ec50(raw, &got) == 0) {
		fprintf(stderr, "decode_ec50(0x%llx) unexpectedly valid: %ld\n",
			raw, got);
		failures++;
	}
}

static void expect_dmi(const char *name, int want)
{
	int got = panasonic_ec_dmi_allowed(name);

	if (got != want) {
		fprintf(stderr, "dmi_allowed(%s) failed: got %d want %d\n",
			name ? name : "<NULL>", got, want);
		failures++;
	}
}

int main(void)
{
	expect_invalid(0xFFFFULL);
	expect_invalid(0x1088ULL);
	expect_invalid(0x1089ULL);
	expect_invalid(0xFFFFFFFFULL);

	expect_ok(0x1087ULL, 149950);
	expect_ok(0x0AACULL, 50);
	expect_ok(0x0AABULL, 10050);
	expect_ok(0x0B10ULL, 10050);
	expect_ok(3000ULL, 26850);

	expect_dmi("CFSV1", 1);
	expect_dmi("CFSV1-2", 1);
	expect_dmi("CFSV1RDLVS", 1);
	expect_dmi("CFSV2-1", 0);
	expect_dmi("XCFSV1-2", 0);
	expect_dmi("cfsv1-2", 0);
	expect_dmi("", 0);
	expect_dmi(NULL, 0);

	if (failures) {
		fprintf(stderr, "panasonic-ec core selftest: %d failure(s)\n",
			failures);
		return 1;
	}
	printf("panasonic-ec core selftest: OK\n");
	return 0;
}
