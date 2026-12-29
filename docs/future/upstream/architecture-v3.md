# CF-SV1 Linux Upstream Architecture Plan (v3)

> **Project status: FUTURE PROJECT — not scheduled, not implemented.**
> This is a design baseline only. The current product remains the
> out-of-tree DKMS `panasonic_ec` module plus the Rust `sv` daemon. Phase 0
> has not started, no upstream patch is submitted by this repository, no
> control code is changed by this document, and the six-state arbitration
> model is not part of the first upstream patch series.
>
> Research/design date: 2026-12-29. Repository baseline inspected:
> `numuly/cf-sv1-thermal` master at
> `0f3cbb9b3a0d9dbc39353081e330167f4a119bee`. Scope: current 2.x code
> only. The archived `CF-SV1 Thermal old/` tree and Git history are
> excluded.
>
> Companion contract: [`ec-ownership-matrix.md`](ec-ownership-matrix.md).

## 1. Executive decision

The long-term goal should **not** be to move the whole `sv` application
into the Linux kernel. The realistic upstream goal is limited and split
into two independently viable stacks:

1. **Upstream Linux stack (preferred first upstream work):** identify the
   supported Panasonic model; own/discover ACPI/EC access safely; expose
   read-only hardware telemetry (hwmon/thermal) and, later, coarse
   firmware profiles through `platform_profile`. Upstream must have a
   single hardware owner; it should not carry the full `sv` policy engine
   or a six-state arbitration machine in its first series.
2. **Optional DKMS fine-control backend:** `panasonic_ec` remains the
   out-of-tree kernel owner for `sv`'s continuous PI fan loop,
   fine-grained PL1/PL2, fan curves, and manual fan setpoint (`_FSL`).
   `sv` retains these capabilities through this optional backend for the
   foreseeable future.

The following route is an explicit architectural decision, not a
temporary hope:

- Upstream first pursues **read-only telemetry and coarse
  `platform_profile`**.
- `sv`'s PI fan loop, fine-grained PL, curve, and manual fan control stay
  in the **optional DKMS backend**. Upstream acceptance of a vendor-specific
  fine-control ABI is **not** a prerequisite for `sv` to keep working.
- If the optional DKMS backend is absent, `sv` may operate in a reduced
  capability mode using upstream read-only telemetry and coarse profile
  selection, but it must report the loss of PI/fine-control capability
  explicitly. It must not silently pretend the coarse interface provides
  equivalent control.
- Fine-grained control moves upstream only if a future upstream interface
  actually provides equivalent semantics and ownership guarantees.

This route also defines the first upstream safety prerequisite: resolve
the ownership collision between the existing profile provider and any
fine-control writer, and make auto-loading fail closed on kernels that
already contain an independent upstream writer. A userspace rule such as
"do not run PPD and sv together" is insufficient because any process can
write the kernel's sysfs provider and kernel safety work can write EC/AML
methods independently.

Do not start a large driver rewrite now. First finish the design
baseline and, when this future project is activated, produce the
method-to-call-site matrix and a minimal single-owner read-only series.

## 2. What exists today

### 2.1 Current project shape

The inspected repository describes the current 2.x implementation as:

- `kernel/panasonic-ec/`: out-of-tree C module, `panasonic_ec`,
  exposing hwmon temperature telemetry and vendor-specific
  controlled-write attributes.
- `userspace/`: one Rust crate and one `sv` binary, used as daemon and
  CLI.
- systemd, udev, DKMS, and Debian/RPM/Arch packaging.
- The module owns the ACPI/EC transaction path; `sv` accesses its sysfs
  ABI rather than issuing raw AML or EC-port writes.

The current design's core principle — one kernel-side EC transaction
owner with a non-privileged userspace policy daemon — remains the right
foundation.

### 2.2 Important current implementation facts

The current module is not just a read-only sensor driver. Its operation
whitelist includes `TFN1._FSL`, `SEFM`, `SEPL`, and `EC88`; its state
machine implements firmware/managed ownership, heartbeat, watchdog,
thermal trip, and suspend/resume handback.

The current thermal work also runs independently of `MANAGED` ownership
and can issue a safety/handback sequence on a trip. The module README
and ABI documentation explicitly record that a thermal trip can write
EC/AML state even while ownership is `FIRMWARE`. This behavior must be
part of the future ownership design; it cannot be treated as a passive
monitoring thread.

Two current engineering risks also remain relevant and must not be hidden
by an upstreaming effort:

1. `panasonic_ec_zone_temp()` uses `thermal_zone_get_zone_by_name()`
   followed by `thermal_zone_get_temp()` on a raw returned pointer. The
   target kernel headers previously checked by the project did not
   provide a suitable refcounted lookup/put pair. A concurrent
   unregister by another thermal-zone provider remains a lifetime
   concern.
2. The userspace fan gate historically had a RAPL-power-loss failure
   mode where an unavailable power reading could leave an idle gate
   selected. The current baseline treats unknown power as the Load gate
   with a regression test; any future backend refactor must preserve
   that fail-safe behavior.

These risks are reasons to keep the upstream work staged and
evidence-driven, not reasons to stop the future design work.

## 3. Existing upstream foothold: Panasonic platform_profile

A v5 series was posted on 2026-12-03:

- Patch 1 adds `platform_profile` support in the
  `drivers/platform/x86/panasonic-laptop.c` source file.
- Patch 2 adds the CF-SV1-2 DMI entry, reusing the CF-SR4 mapping.
- The cover letter describes testing on CF-RZ6, CF-SV8, CF-QV9, CF-SR4,
  and CF-SV1-2.
- As of this research date, the thread index still lists v5 as **In
  review**. No merge into mainline was verified; current mainline
  `panasonic-laptop.c` has no `platform_profile`/`SEFM`/`SEPL` support.

### 3.1 What v5 actually implements

An important implementation detail is easy to miss: v5 does **not** merge
the profile into the existing hotkey driver's private state. Patch 1
adds a separate `platform_driver` named `panasonic-platform-profile`
plus a simple `platform_device` inside the same `panasonic-laptop`
kernel module. It has its own DMI quirk table, separately obtains the
`PNP0C09` EC handle, and registers a `platform_profile` device. It shares
no mutex, ownership state, or private operation layer with the hotkey
driver, and of course none with `panasonic_ec`.

For the CF-SV1-2 mapping in the submitted series:

| Profile | Firmware fan policy | Firmware TDP policy |
|---|---|---|
| `cool` | active | locked |
| `quiet` | passive | locked |
| `performance` | active | unlocked |
| `custom` | passive | unlocked; not an exposed writable choice |

The provider reads `CEFM` and `EPLE` on every `get()` and writes
`SEFM`/`SEPL` on `set()`. It does not write `EC88`, `0x79`, `0xCA`, or
`0xCB`. It does not inspect or release `TFN1._FSL`.

### 3.2 What v5's readback and evidence do not cover

- v5 reads only `CEFM`/`EPLE`. Those bytes report the policy pair, not the
  effective fan state when `_FSL` is nonzero, and not the actual curve or
  PL values after firmware re-derivation.
- `SEFM`/REFM re-derives `0x79` from `CEFM`; `SEPL`/REPL re-derives
  `0xCA`/`0xCB`. Those overwrites cannot be detected through
  `CEFM`/`EPLE`, and the control registers have no trusted readback.
- v5 does not touch `_FSL`, does not release it, and does not report a
  masked fan policy. A nonzero `_FSL` can therefore leave `platform_profile`
  reporting the requested profile while its fan component is masked.
- v5's two-method `set()` is ordered (fan first when unlocking, TDP first
  when locking), but it has no shared transaction lock with `panasonic_ec`
  and no rollback for a failure after the first method.
- The 2026-12-04 `Tested-by` was corrected the same day. The correction
  says the test was on Debian 13, `7.3.4+deb13-amd64`, built out-of-tree
  against that kernel's headers, on **AC only**, with `sv` off,
  power-profiles-daemon stopped and masked, and thermald not running.
  Two scripted s2idle checks (cool and quiet) kept the profile across
  resume and a write after resume reached the EC. The 3x4 AC campaign
  used direct `acpi_call` writes of `SEFM`/`SEPL`, not the module's
  `profile` store; the module was loaded only to report the profile.
- Both the legacy node and the class node accepted and read back
  `cool`/`quiet`/`performance`; they differ in the errno used for
  unsupported values, `custom` is read-only, and `max-power` is a valid
  profile value but not exposed by this driver (writes return
  `EOPNOTSUPP`).
- The evidence does not cover battery/AC transitions, concurrent profile
  writes, coexistence with `panasonic_ec`, active PPD/desktop power
  management, other BIOS versions or SKUs, thermal/power stress,
  dual-writer fault injection, or a mainline build. A `Tested-by` is not
  maintainer acceptance or a merge.

### 3.3 platform_profile sysfs semantics

The current kernel documentation defines the firmware-independent class
interface under `/sys/class/platform-profile/platform-profile-X/`, with
`name`, `choices`, and `profile` attributes per registered provider.
Userspace must enumerate class devices and select by `name`; it must not
hard-code one global path.

The legacy aggregate `/sys/firmware/acpi/platform_profile` and
`platform_profile_choices` interface is deprecated. Removal is intended
after the 2028 LTS kernel once userspace has migrated; compatibility is
still enabled by default and accessing a legacy attribute emits a
one-time notice.

With multiple providers, the legacy interface exposes only profile choices
common to all providers. If providers have different selected profiles,
the legacy aggregate displays `custom`; writing a common profile through
the aggregate applies it to all providers sequentially and does not roll
back providers already changed if a later provider fails. `custom` is not
writable through the aggregate. Per-provider class devices remain the
authoritative way to read/write each provider and inspect its resulting
state.

The framework does **not** provide:

- continuous fan duty control or a PI fan governor;
- measured fan RPM (the CF-SV1-2 `_FST[1]` value is a setpoint, not RPM);
- EC temperature telemetry;
- a heartbeat/watchdog or `sv` ownership protocol;
- the complete thermal safety behavior in `panasonic_ec`;
- arbitrary fine-grained PL1/PL2 control; or
- cross-driver EC/AML ownership arbitration. Supporting multiple
  `platform_profile` providers does not make writes to the same firmware
  methods safe.

## 4. The architectural blocker: two drivers can write the same firmware controls

The v5 `panasonic-laptop` profile provider writes `SEFM`/`SEPL` through
its own `platform_driver`. The current `panasonic_ec` module also
includes `SEFM`/`SEPL` in its control and safety/handback operation
plans.

The two drivers share no mutex, ownership state machine, transaction
arbiter, or firmware-state model. ACPICA serializes an individual AML
method invocation, so the problem is not simultaneous execution of one
AML bytecode call: it is interleaving of multi-call transactions,
conflicting intent, and each writer re-deriving or masking the other's
state.

The conflict is stronger than "both write `SEFM`/`SEPL`":

- `SEFM`/REFM re-derives the custom `0x79` curve from `CEFM`;
- `SEPL`/REPL re-derives the custom `0xCA`/`0xCB` PL values from `EPLE`;
- a nonzero `_FSL` makes the EC ignore `0x79` and masks the profile's fan
  policy effect; v5 neither checks nor releases `_FSL`;
- `0x79`, `0x77`, `0xCA`, and `0xCB` have no trusted readback, while
  `CEFM`/`EPLE` can report a coherent profile despite overwritten curve/PL
  or a masked fan. Existing readback therefore cannot discover these
  overwrites.

Therefore:

**Do not enable the upstream profile provider and the current
`panasonic_ec` write path together on a live CF-SV1 system until a
kernel-level single-owner design has been implemented and tested.**

### 4.1 Required DKMS auto-load guard for future kernels

The current packaging auto-loads `panasonic_ec` through
`modules-load.d`. If a future distribution kernel includes v5 (or a
later upstream writer), the system could auto-load both independent
writers at boot. This must be prevented even before a shared kernel
ownership layer exists. The guard is a containment measure, not a
substitute for kernel ownership:

1. **Boot/load gate (packaging bridge):** Do not blindly auto-load
   `panasonic_ec` on a kernel that provides the upstream Panasonic
   profile provider. Before the auto-load decision, ensure
   `panasonic_laptop` has been probed/loaded and inspect
   `/sys/class/platform-profile/*/name` (and any future explicit
   upstream ownership marker). If the upstream provider
   `panasonic-platform-profile` or another upstream Panasonic hardware
   owner is present, skip auto-loading `panasonic_ec`, leave one stack in
   charge, and report the conflict. If the check cannot positively prove
   the upstream writer is absent, fail closed (do not auto-load).
   The exact mechanism must be revalidated against the final merged
   upstream code; an explicit upstream capability/ownership marker is
   preferable to DMI/version guessing.
2. **Kernel/probe fail-closed check:** Any future `panasonic_ec` probe
   must refuse control ownership with `-EBUSY` if an upstream owner or
   provider is already registered, before taking any EC write path.
   Conversely, a future upstream owner must coordinate with the same
   ownership token; a probe check alone cannot stop a later-loaded
   independent writer.
3. **Userspace preflight:** `sv` and its doctor/preflight must detect the
   upstream provider and refuse to enter managed mode while an
   uncoordinated second writer exists. They must not silently switch
   control ABIs or assume PPD is masked.
4. **No auto-promotion of v5 as-is:** Because current v5 has no shared
   ownership token and no probe-time coordination, a distro kernel
   carrying it unchanged is incompatible with auto-loaded `panasonic_ec`.
   Until Phase 1 ownership exists, an operator must explicitly choose
   one stack (upstream profile/telemetry **or** legacy DKMS control with
   the upstream provider disabled); both must never be enabled together
   by default. Manual `modprobe` of both is unsupported and unsafe.

## 5. Target architecture

### 5.1 Logical layers

```text
Upstream standard stack (always optional/reduced mode for sv)
  Applications / desktop / power-profiles-daemon
                       |
             Linux standard interfaces
        platform_profile / hwmon / thermal / powercap
                       |
          One Panasonic kernel hardware owner
          - DMI and ACPI device matching
          - serialized AML/EC transactions
          - read-only telemetry; coarse profile only
          - explicit ownership/safety invariants
                       |
               Panasonic firmware / EC

Optional DKMS fine-control backend (current sv capabilities)
  Rust sv daemon (policy, CLI, diagnostics)
                       |
          panasonic_ec kernel ABI (controlled writes)
          - PI fan loop / manual _FSL
          - fine-grained PL1/PL2 and curve selection
          - safety/handback and lifetime
                       |
               Panasonic firmware / EC
```

The diagram is logical. In any deployed configuration, every physical
control method has exactly one kernel-side owner at a time. The two
stacks must not run independent writers against the same methods.

### 5.2 Preferred ownership model

Use one kernel-side arbitration point for all shared ACPI/EC methods
whenever a driver exposes controls. That owner may expose multiple
interfaces, but those interfaces must call the same internal
operation/state layer protected by the same lock and ownership state.

- `platform_profile` is the coarse firmware-policy interface.
- hwmon is for measured sensor values and controls whose semantics
  match hwmon.
- thermal is for thermal zones, trips, and cooling-device integration
  where the hardware model genuinely fits.
- `sv` uses its supported kernel ABI; it must not bypass it with raw AML
  or direct EC-port access. In the upstream-only stack it uses read-only
  telemetry and coarse profile; fine-grained PI/PL/curve control requires
  the optional DKMS backend until an equivalent upstream interface exists.
- The safety path belongs to the same owner and must have explicitly
  defined authority to override normal policy.

Do not assume that the kernel must accept a new MFD/auxiliary-bus
hierarchy. Start with a small internal core in the existing Panasonic
platform driver or a narrowly scoped dedicated platform driver.
Introduce MFD or child devices only if multiple independently maintained
functions and real device/resource boundaries justify them.

### 5.3 Viable implementation strategies

**Strategy A — extend `panasonic-laptop` (preferred to investigate
first)**

Move the relevant CF-SV1-specific EC transaction and state-management
functionality into the existing Panasonic platform driver, or refactor
that driver so `platform_profile`, hwmon, and any cooling-device
interfaces share the same private operation layer.

This is not satisfied by merely putting code in the same `.c` file or
kernel module. The v5 profile provider is already a separate
`platform_driver` inside `panasonic-laptop.c` with its own EC handle and
no shared lock or state; that still races. Strategy A requires one
private operation layer with a shared mutex and one ownership state
machine used by the hotkey/profile/telemetry/control paths on the target
model.

Advantages: one driver owns the shared ACPI methods; avoids two
independent drivers racing on `SEFM`/`SEPL`; reuses existing Panasonic
DMI/ACPI matching and maintainer context.

Costs: the current `panasonic_ec` module has substantial model-specific
behavior and safety logic; a large all-at-once patch would be difficult
to review; maintainers may prefer the existing driver to remain focused
on hotkeys/backlight/profile.

**Strategy B — a dedicated Panasonic CF-SV1 platform driver**

Create a dedicated driver under `drivers/platform/x86/` (or another
maintainer-selected location) that owns all CF-SV1-specific AML/EC
methods and registers the appropriate standard interfaces. The existing
`panasonic-laptop` driver must then not independently write methods
owned by the new driver on those models; that exclusion must be explicit
in code, not inferred from module load order.

Advantages: cleaner separation of generic Panasonic hotkeys from CF-SV1
thermal hardware; easier to scope DMI-specific behavior.

Costs: duplicate ACPI/EC access logic or shared internal interfaces must
be avoided; maintainers may reject a new driver if the functionality
belongs in `panasonic-laptop`; cross-driver ownership still must be
explicit.

**Do not implement Strategy A and Strategy B simultaneously.** Ask the
platform-driver-x86 maintainers which direction they prefer before a
large code move.

## 6. Standard Linux interfaces: what belongs where

| Function | Upstream interface | Design rule |
|---|---|---|
| Coarse firmware fan/TDP presets | `platform_profile` | Keep only meaningful preset states; report unmapped states as `custom`. Must be routed through the single owner if fine controls coexist. |
| EC temperature channels | hwmon | Expose valid measured temperatures with labels and correct units. |
| Fan setpoint | hwmon PWM only if semantics match | Never expose `_FST[1]` as RPM. Verify whether `_FSL` is a true PWM percentage or a vendor setpoint before choosing `pwm1`. Not an assumed upstream ABI. |
| Fan as thermal actuator | thermal cooling device, if useful | Only if discrete cooling states and thermal-zone binding are meaningful and safe. |
| CPU package PL1/PL2 | Prefer existing powercap/RAPL where hardware ownership allows; otherwise keep vendor-specific in optional DKMS | Do not pretend a firmware policy toggle is arbitrary watt-valued PL control. Avoid competing with Intel RAPL. Fine PL remains a DKMS capability until an equivalent upstream interface exists. |
| CPU EPP/turbo | Existing CPUFreq/intel_pstate interfaces | Do not duplicate standard kernel interfaces in the Panasonic driver. |
| Fine fan/curve/PL control | Optional DKMS `panasonic_ec` vendor ABI | `sv`'s PI loop, arbitrary PL, curve selection, and manual `_FSL` are not required to become upstream. Upstream vendor-ABI acceptance is not a prerequisite for `sv`. |
| EC ownership, heartbeat, firmware handback, vendor safety counters | Small documented vendor-specific ABI, only if maintainers accept it; otherwise keep downstream | Do not force non-standard concepts into hwmon or thermal attributes. The six-state model is a downstream compatibility/target contract, not the first upstream patch. |
| PI fan algorithm, AC/battery policy, user configuration | Rust userspace `sv` | Keep policy out of the hardware driver unless a specific safety invariant requires kernel enforcement. `sv` uses DKMS controls for fine-grained policy and upstream interfaces only for coarse/read-only functions. |

The current module's `power1_cap` should not automatically be assumed to
be the correct upstream ABI. Its 3–20 W range and its interaction with
`SEPL`/firmware policy are device-specific. First determine whether the
generic powercap framework can represent the actual control without
fighting the Intel RAPL driver or firmware; if not, leave it in the
optional DKMS backend.

## 7. Migration plan

### Phase 0 — architecture and safety contract (future; not started)

Deliver:

- `docs/future/upstream/architecture-v3.md` and
  `docs/future/upstream/ec-ownership-matrix.md` (this future-project
  design baseline);
- a list of every AML method/register read and write, with call sites
  and execution contexts;
- a test matrix for firmware mode, managed mode, safety trip, watchdog,
  suspend/resume, reboot, and module unload;
- the initial DKMS auto-load guard design and its failure behavior.

Exit criteria: one owner is identified for every write operation;
thermal safety writes while in firmware mode are explicitly accounted
for; all known hazards have an owner and a regression test plan.

### Phase 1 — first upstream series: single owner + read-only telemetry

Choose Strategy A or B with maintainer input. The first upstream series
must establish the single hardware owner/invariants and submit the
smallest useful **read-only** support:

- exact tested CF-SV1-2 DMI identity (additional models only with
  evidence);
- ACPI/EC discovery and lifetime management;
- hwmon temperature channels and labels;
- robust error reporting and documentation.

Do not include the whole Rust policy engine, package scripts, the full
six-state arbitration machine, vendor fine-control ABI, or an unbounded
watchdog in this first series. Do not leave an independent profile
writer alongside the owner. If v5's profile support is kept, it must be
routed through the same private operation layer and ownership state, not
remain a separate `platform_driver` with its own EC handle.

Exit criteria: builds across relevant kernel configurations; no resource
leaks or unsafe pointer lifetime assumptions; no writes on probe or
ordinary telemetry reads; documented ABI and successful hardware
testing; the DKMS auto-load guard prevents coexistence with any
uncoordinated provider.

### Phase 2 — coarse profile routed through the owner

Integrate `platform_profile` with the same kernel-side owner. Enforce
the `_FSL` rule: if `_FSL` is nonzero, a profile set whose fan policy
would be affected returns `-EBUSY` and does not silently release the
user's manual fan setting. Report the masked state in diagnostics.
Account for `SEFM`/`SEPL` re-deriving `0x79`/`0xCA`/`0xCB` and do not
claim `CEFM`/`EPLE` readback proves curve/PL state.

### Phase 3 — carefully scoped safety support

Upstream only safety behavior that is demonstrably hardware-specific,
necessary, and maintainable in the kernel. Avoid importing the full
`sv` daemon policy state machine. The driver should enforce hardware
invariants and safe handback; userspace chooses policy. Any kernel
watchdog must have a precise purpose, bounded work, robust PM behavior,
and a documented failure mode.

### Phase 4 — optional userspace integration

Keep `sv` as an independent project with a capability-based backend
model:

- **Upstream backend:** read-only telemetry and coarse `platform_profile`
  where available. This is a reduced mode; report the capabilities that
  are not available.
- **DKMS backend:** current `panasonic_ec` fine-grained fan/PL/curve
  controls, retained as an optional package backend while it remains
  useful.
- **No silent switching:** `sv` must not silently switch between
  incompatible ABIs or write both control paths. Version/capability
  checks and explicit conflict reporting are required. Migrate
  fine-grained control only if an upstream interface provides equivalent
  capability and ownership.

## 8. How to upstream the work

Linux kernel development is maintainer-led and patch-series based. The
expected route is:

1. Identify the responsible subsystem and maintainer using
   `MAINTAINERS`; for this work, start with `platform-driver-x86`, and
   consult hwmon/thermal/powercap maintainers only for patches that
   touch those subsystems.
2. Discuss the driver-placement and ownership design with maintainers
   before sending a large implementation.
3. Work against the maintainer's current development tree, not an
   arbitrary old kernel snapshot. State the base commit in the cover
   letter or generated patch series.
4. Send small, logically separated patches to the relevant mailing lists,
   with a cover letter explaining the user problem, hardware behavior,
   design, and testing.
5. Respond to review, revise the series, and send a new version. A
   `Tested-by` is valuable evidence but is not maintainer acceptance or
   a merge.
6. Track the series through the maintainer tree and `linux-next`, then
   mainline. Keep downstream/DKMS support while distributions adopt the
   upstream kernel.

For every hardware claim, provide exact model/DMI and BIOS version;
kernel version and configuration; reproducible test procedure; raw logs
and expected/observed values; failure, suspend/resume, and reboot
results; and a clear distinction between tested behavior, inference, and
untested cases.

Run the kernel's expected style/static/build checks (including
`checkpatch.pl`, relevant compiler configurations, and sparse where
applicable). Use `git format-patch` with base information and the kernel
community's normal email workflow.

## 9. What should not be upstreamed as-is

Do not propose these as a single kernel patch:

- the Rust daemon or CLI;
- TOML parsing, systemd integration, Debian/RPM/Arch packaging;
- the PI fan governor and user preference policy;
- arbitrary user-configurable EC/AML access;
- the current sysfs ABI without a fresh ABI review;
- the full six-state ownership arbiter in the first series;
- experimental vendor `0xFF`/staging behavior;
- an unbounded or generic-purpose kernel watchdog;
- undocumented hard-coded thermal thresholds without a hardware rationale
  and maintainer discussion;
- a second independent profile writer that does not share the hardware
  owner's private operation layer, lock, and ownership state.

The kernel should expose hardware capability and enforce safety
invariants, not become a distro-specific product manager. The optional
DKMS backend remains where `sv`'s fine-grained PI/PL/curve capabilities
live until an equivalent upstream control interface exists.

## 10. Immediate work recommendation (future project)

This project is explicitly **future/unscheduled**. When activated:

1. Freeze the ownership matrix before touching control code.
2. Produce the method-to-call-site-to-execution-context inventory.
3. Add regression tests for all AML write plans and safety transitions.
4. Resolve the thermal-zone lifetime issue and RAPL-loss fan-gate issue.
5. Design and test the DKMS auto-load guard against a kernel carrying
   v5, including built-in and module load-order cases.
6. Prepare the minimal single-owner read-only upstream driver proposal.
7. Ask the platform-driver-x86 maintainers whether the CF-SV1 hardware
   functions should extend `panasonic-laptop` or live in a dedicated
   driver.

Do not do now: split the module into MFD/auxiliary devices; rewrite the
Rust daemon; port the PI algorithm into the kernel; remove the DKMS path
or make its vendor ABI a prerequisite for upstream; carry the six-state
arbiter in the first upstream series; claim the v5 profile patch is
merged; enable both independent writers automatically.

## 11. Research references

- Panasonic v5 cover letter:
  https://lkml.iu.edu/hypermail/linux/kernel/2612.0/07770.html
- Panasonic v5 patch 1/2:
  https://lkml.rescloud.iu.edu/hypermail/linux/kernel/2612.0/07771.html
- Panasonic v5 patch 2/2:
  https://lkml.rescloud.iu.edu/hypermail/linux/kernel/2612.0/07772.html
- CF-SV1-2 v5 `Tested-by`:
  https://lkml.rescloud.iu.edu/2612.0/11192.html
- CF-SV1-2 `Tested-by` correction (2026-12-04):
  https://lkml.rescloud.iu.edu/2612.0/11249.html
- v5 discussion index/status:
  https://kernelthread.org/s/panasonic-laptop-acpi-extras-driver
- Platform profile ABI and multi-provider semantics:
  https://www.kernel.org/doc/html/next/userspace-api/sysfs-platform_profile.html
- Linux kernel development process:
  https://www.kernel.org/doc/html/latest/process/2.Process.html
- Submitting patches guide:
  https://www.kernel.org/doc/html/latest/process/submitting-patches.html
- hwmon sysfs ABI:
  https://www.kernel.org/doc/html/latest/hwmon/sysfs-interface.html
- Thermal sysfs API:
  https://www.kernel.org/doc/html/next/driver-api/thermal/sysfs-api.html

---

This document is a future-project architecture proposal and research
summary. It does not claim maintainer approval, patch acceptance, merge,
implementation, or completion of any unverified hardware test.
