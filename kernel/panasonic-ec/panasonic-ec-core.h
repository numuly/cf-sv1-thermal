/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef PANASONIC_EC_CORE_H
#define PANASONIC_EC_CORE_H

/*
 * Pure helpers shared by the kernel module and host self-tests.
 * No kernel-only types are used here.
 */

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

#endif /* PANASONIC_EC_CORE_H */
