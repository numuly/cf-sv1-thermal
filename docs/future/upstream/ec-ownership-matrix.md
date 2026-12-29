# CF-SV1 EC / Firmware Ownership Matrix

> **Project status: FUTURE PROJECT — design baseline only, not scheduled,
> not implemented.** This contract does not change current control code.
> The current product remains the out-of-tree DKMS `panasonic_ec` module
> plus the Rust `sv` daemon. Phase 0 has not started, no upstream patch is
> submitted by this repository, and the six-state model is a downstream
> coordination/target contract, not part of the first upstream patch
> series.
>
> Baseline inspected: `numuly/cf-sv1-thermal` master at
> `0f3cbb9b3a0d9dbc39353081e330167f4a119bee` (2026-12-29). Scope: current
> 2.x implementation only; excludes archived `CF-SV1 Thermal old/`.
>
> Companion architecture: [`architecture-v3.md`](architecture-v3.md).

## 1. Non-negotiable rule

**Every physical control method must have exactly one authorized writer
at a time.**

The Linux `platform_profile` framework does not arbitrate ACPI/EC writes
between separate drivers. Supporting multiple `platform_profile`
providers does not make writes to the same firmware methods safe. A Rust
daemon's policy does not prevent another userspace process from writing a
kernel sysfs provider, and kernel safety work can execute independently of
daemon state.

ACPICA serializes an individual AML method invocation. The collision is
therefore **not** simultaneous execution of two AML bytecodes; it is
interleaving of multi-call transactions, conflicting intent, and each
writer re-deriving or masking the other's state.

The current `panasonic_ec` module and the submitted v5 `panasonic-laptop`
profile provider both use `SEFM` and `SEPL`:

- v5 adds a **separate `platform_driver`** (`panasonic-platform-profile`)
  plus a simple `platform_device` inside the `panasonic-laptop` module.
  It has its own DMI quirk table and its own `PNP0C09` EC handle. It
  shares no mutex, ownership state, or private operation layer with the
  hotkey driver, and none with `panasonic_ec`.
- `SEFM`/REFM re-derives `0x79` from `CEFM`; `SEPL`/REPL re-derives
  `0xCA`/`0xCB` from `EPLE`. The profile patch does not write `EC88`
  directly, but still overwrites the custom curve/PL state through these
  firmware side effects.
- `TFN1._FSL` overrides can mask the profile fan policy. v5 does not read,
  release, or report `_FSL`; `get()` reads only `CEFM`/`EPLE` and can
  report a coherent profile while the fan effect is masked.
- `0x79`, `0x77`, `0xCA`, and `0xCB` have no trusted readback. Existing
  `CEFM`/`EPLE` readback cannot discover that a custom curve or PL value
  was overwritten.

Until a shared kernel ownership layer exists:

- do not enable both write paths for the same methods on one machine;
- auto-loading must fail closed when a future kernel carries an
  uncoordinated upstream writer (see §9);
- `sv` must refuse managed mode when it detects an uncoordinated second
  writer rather than silently switching ABIs.

## 2. Actors

| Actor | Intended responsibility | Must not do |
|---|---|---|
| Panasonic firmware / AML | Baseline fan and power policy; firmware handback behavior | Be assumed to honor a manual `_FSL` override while it is active, or to preserve custom curve/PL across `SEFM`/`SEPL`/wake re-derivation |
| `panasonic-laptop` hotkey driver | Hotkeys, backlight, other existing platform functions | Share state with the v5 profile sub-driver without an explicit private operation layer; independently write `SEFM`/`SEPL` |
| v5 `panasonic-platform-profile` provider | Coarse `cool` / `quiet` / `performance` firmware profile through its own `platform_driver` | Race `panasonic_ec` or the hotkey driver on `SEFM`/`SEPL`; claim the fan policy is effective while `_FSL` masks it; detect curve/PL overwrite via `CEFM`/`EPLE` |
| `panasonic_ec` kernel module (optional DKMS backend) | Current controlled EC hardware ABI, telemetry, fine-grained fan/PL/curve control, and safety handback; retains `sv`'s PI/fine-control capabilities | Share write ownership informally with another driver; require its vendor ABI to be accepted upstream before `sv` can work |
| Rust `sv` daemon | PI policy, desired fine fan/PL state, heartbeat, AC/battery policy; capability-based upstream reduced mode where applicable | Execute raw AML/EC writes; bypass the kernel ABI; claim standard `platform_profile` provides equivalent fine control; silently switch between incompatible backends |
| PPD / desktop power manager | Select platform profiles through standard Linux interfaces | Be assumed to coordinate with private `panasonic_ec` controls unless the single owner implements that coordination |
| Thermal framework / hwmon clients | Consume standard telemetry and cooling interfaces | Be treated as an EC transaction lock or cross-driver arbiter |
| DKMS/load gate and `sv` preflight | Detect an upstream Panasonic provider/owner on future kernels; refuse conflicting auto-load/managed mode; report conflict | Rely only on module load order or a userspace "don't run PPD" rule |

## 3. Method-level matrix

The "v5 profile patch" column describes the posted series, not a claim
that it can safely run alongside `panasonic_ec`.

| Hardware method / resource | Purpose | Current access in `panasonic_ec` | v5 profile patch access | Target single-owner rule | Notes / hazards |
|---|---|---|---|---|---|
| `EC50(reg)` | Read EC temperature channels | Read | None | Panasonic hardware owner; read-only telemetry | Serialize with other AML/EC operations as required by firmware behavior. |
| `CEFM` | Read fan policy state | Read path / state observation | Read | Same Panasonic owner | Readback reflects the policy byte only; it is not proof that the fan policy is effective when `_FSL` is nonzero, and not proof of curve state. |
| `EPLE` | Read TDP lock state | Read path / state observation | Read | Same Panasonic owner | Same rule as `CEFM`; does not reveal overwritten `0xCA`/`0xCB` values. |
| `SEFM` | Set firmware fan policy | Yes, including control/safety plans | Yes (`set()`) | One shared Panasonic kernel owner | Direct conflict. `SEFM`/REFM re-derives `0x79` from `CEFM`. Not atomic with `SEPL`. |
| `SEPL` | Set firmware TDP policy | Yes, including control/safety plans | Yes (`set()`) | One shared Panasonic kernel owner | Direct conflict. `SEPL`/REPL re-derives `0xCA`/`0xCB` from `EPLE`. Not atomic with `SEFM`. |
| `TFN1._FSL(n)` | Fan setpoint/override | Yes (manual fan and controlled use) | No (v5 neither checks nor releases it) | Same owner for all transitions affecting fan policy | `_FSL != 0` masks the profile fan policy. Proposed coordinated rule: a profile write affecting fan policy returns `-EBUSY` and does not silently release `_FSL`; status reports `masked_by_fsl`. |
| `EC88(0xB5, ...)` | Vendor EC mailbox operations, including curve/PL-related operations | Yes | None | Panasonic hardware owner | Keep strict whitelist, argument validation, and transaction ordering. v5 does not use this path, but its `SEFM`/`SEPL` side effects conflict with it. |
| `0x79` curve state | EC fan curve selection | Via `EC88` path | Not written directly; overwritten by `SEFM`/REFM | Panasonic hardware owner | `_FSL != 0` makes EC ignore `0x79`; `SEFM` re-derives it from `CEFM`. No trusted readback; `CEFM`/`EPLE` cannot detect loss. |
| `0xCA` / `0xCB` PL registers | Fine-grained PL values | Via `EC88` path | Not written directly; overwritten by `SEPL`/REPL | Panasonic hardware owner | Also re-derived by wake `WAK`; write ordering must be explicit; no trusted readback; `CEFM`/`EPLE` cannot detect loss. |
| Intel RAPL / powercap | Package power telemetry and generic cap | Read by userspace; separate kernel driver owns its interface | Firmware PL mode may affect observed package power | Intel RAPL driver for its own controls; Panasonic owner only for AML policy | Avoid two independent package power limit writers. |
| CPU EPP / turbo | CPU performance preference / turbo enable | Existing CPU interfaces | Not owned by the profile patch's Panasonic quirk | CPUFreq/intel_pstate or established kernel interface | `sv` may orchestrate through standard interfaces, not invent a parallel ABI. |

## 4. Execution-context matrix

| Event / operation | Current behavior or risk | Required target behavior |
|---|---|---|
| Module probe / DKMS auto-load | `panasonic_ec` is auto-loaded via `modules-load.d`; default ownership is `FIRMWARE`; probe path expected not to write control state. A future kernel with v5 could auto-load both writers. | Probe must not write control state except explicitly justified, documented initialization. Auto-load gate must verify that no upstream Panasonic provider/owner is present; if it cannot prove absence, fail closed and do not load `panasonic_ec`. Probe itself must fail with `-EBUSY` before any EC write if an upstream owner is already registered. |
| v5 profile driver probe/registration | Registers a separate `platform_profile` class device; no shared lock/state with hotkey driver or `panasonic_ec`. | Profile support must register under the single owner/private operation layer, or not coexist with the legacy writer. An unchanged independent v5 provider must not be enabled alongside auto-loaded `panasonic_ec`. |
| `sv` managed takeover | Writes ownership and establishes managed heartbeat; controlled operations then become available. | One atomic transition under the shared owner; reject with a visible error if an uncoordinated upstream provider is present, a profile transition is active, or a safety hold is active. The DKMS backend remains optional; absence must produce explicit reduced capability, not false full control. |
| `sv` fan curve change | May release `_FSL`, call `SEFM`, then rewrite curve state. | Single serialized transaction; preserve documented ordering and account for `SEFM` re-deriving `0x79`; report unobservable writes as intent, not verified hardware state. |
| `sv` PL change | May call `SEPL` then reapply custom PL registers. | Single serialized transaction; account for `SEPL` re-deriving `0xCA`/`0xCB` (and wake re-derivation); verify only what is observable; report unsupported combinations. |
| `platform_profile` set through v5 | Writes `SEFM`/`SEPL` in ordered calls; `get()` reads `CEFM`/`EPLE`. No shared transaction lock or ownership check. | Must enter the same owner/arbiter; reject if `SV_MANAGED`/`SAFETY_HOLD`/unknown. If `_FSL != 0` and the write affects fan policy, return `-EBUSY` without modifying `_FSL` or claiming success. Account for `0x79`/`0xCA`/`0xCB` re-derivation; partial failure must not be reported as success. |
| Nonzero `_FSL` active | Can mask the profile fan policy. v5 writes profile anyway and `get()` still reports the profile from `CEFM`/`EPLE`. | Profile transitions affecting fan policy must return `-EBUSY` while `_FSL` is nonzero; never silently release or overwrite a user's manual fan setting. Report `masked_by_fsl` / degraded state. Only an explicit owner/user action releases the override, with release/reapply ordering documented. |
| External profile write / PPD | Provider accepts writes without coordinating with `sv` or the other driver. | Must pass through the single owner's ownership/transition rules; reject or coordinate; status must expose the actual provider state and any conflict. |
| Thermal trip | Current thermal worker can force cool/firmware handback even while ownership is `FIRMWARE`. | Safety authority must be explicit and higher priority than normal controls; transition serialized and visible. Safety must not become an uncoordinated second writer. |
| Heartbeat timeout | Current watchdog returns managed control to firmware. | Safety/handback transition wins over all ordinary profile and `sv` writes. |
| ACPI method failure | Current state machine records failure and attempts a safe handback path. v5 two-call `set()` has no rollback if the second call fails. | Mark hardware state unknown/degraded; prevent stale userspace intent from being reported as actual state; fail safe through the owner; record the first method that succeeded. |
| Suspend prepare | Current module pauses work and hands back firmware. | Quiesce all interfaces, cancel work, complete safe handback before suspend. |
| Resume | Current module resumes in `FIRMWARE`, clears heartbeat, and requires userspace reacquisition. | Re-read actual firmware state; do not infer ownership from pre-suspend state. Re-check provider/ownership conflict before accepting managed takeover. |
| Module unload / reboot | Best-effort handback and work cancellation. | Ensure no work can run after teardown; make handback result observable where possible. |
| Future kernel upgrade carrying v5/upstream profile | Both `panasonic_laptop` and `panasonic_ec` could be loaded independently; user-space "don't run PPD" is insufficient. | DKMS auto-load guard runs before loading `panasonic_ec`, ensures upstream provider is probed/checked, and refuses on conflict; `sv` preflight also refuses. If no reliable positive absence check exists, default to not auto-loading DKMS on kernels known to ship the upstream writer. |

## 5. Proposed ownership state machine

**Scope:** this six-state model is a downstream coordination/target
contract and a candidate model for a future shared owner. It is **not**
part of the first upstream patch series. The first upstream series should
establish one hardware owner and safe read-only interfaces first; it
should not carry the full state machine.

Use explicit states rather than only a boolean `firmware/managed` value:

- `FIRMWARE`: firmware owns normal fan/power policy; telemetry remains
  available.
- `PROFILE`: kernel profile interface is applying or has selected a
  coarse firmware preset.
- `SV_MANAGED`: `sv` owns supported fine-grained fan/PL controls through
  the optional DKMS kernel ABI (and only those explicitly granted).
- `TRANSITION`: a serialized operation is in progress; reject conflicting
  writes.
- `SAFETY_HOLD`: thermal, watchdog, or unrecoverable hardware error has
  overridden normal policy.
- `UNKNOWN`: actual firmware state cannot be read or a transition
  partially failed.

The state machine is conceptual. A simpler implementation may encode some
states as orthogonal flags, but it must preserve the same exclusion
properties.

### Priority order

1. `SAFETY_HOLD` — highest priority; no ordinary writer may override it.
2. `TRANSITION` — temporary lock state; reject concurrent conflicting
   requests.
3. `SV_MANAGED` — fine-grained `sv` policy owns only the controls
   explicitly granted to it.
4. `PROFILE` — coarse profile owns firmware preset methods when no
   fine-grained owner is active.
5. `FIRMWARE` — no software policy writer; firmware defaults operate.

`UNKNOWN` is a fault state, not a low-priority owner. On entry, reject new
writes except a narrowly defined recovery/handback operation.

## 6. Required transition rules

### 6.1 Firmware to profile

1. Verify the hardware owner is not in `SV_MANAGED`, `SAFETY_HOLD`, or
   `UNKNOWN`.
2. Enter `TRANSITION`.
3. If `_FSL` is nonzero and the requested profile affects fan policy
   (v5 profiles all write `SEFM`), abort and return `-EBUSY` without
   modifying `_FSL` or claiming success. Do not silently release the
   user's manual fan setting. Report the masked state through status.
4. Apply `SEFM` and `SEPL` in the hardware-required order through the
   owner.
5. Account for firmware re-derivation: `SEFM`/REFM overwrites `0x79`;
   `SEPL`/REPL overwrites `0xCA`/`0xCB`. Do not claim custom curve/PL
   survived unless the owner explicitly reapplied them and verified
   what is observable.
6. Read back `CEFM` and `EPLE`.
7. Publish the actual mapped profile; if the pair is not mapped, publish
   `custom`. Remember that this readback cannot prove curve/PL or
   effective fan state.
8. Return to `PROFILE`.

### 6.2 Profile to SV managed

1. Reject if safety hold, unknown state, or an uncoordinated second
   writer is present.
2. Enter `TRANSITION`.
3. Read actual `CEFM`/`EPLE`; do not trust only a cached profile sysfs
   value or requested intent.
4. Apply the documented baseline needed by `sv`.
5. Release or establish `_FSL` and custom curve/PL state in the correct
   order. Treat `SEFM`/`SEPL` side effects as part of the transition.
6. Verify only what can be observed; record unobservable writes as intent,
   not verified hardware state.
7. Start heartbeat only after the managed transition succeeds.
8. Enter `SV_MANAGED`.

### 6.3 SV managed to profile / firmware

1. Stop accepting new fine-grained writes.
2. Enter `TRANSITION`.
3. Stop or invalidate the userspace heartbeat.
4. For owner-initiated handback, release `_FSL` if the owner holds it.
   For an external profile request while a user-owned `_FSL` is active,
   return `-EBUSY` rather than silently releasing it.
5. Apply the target profile or firmware handback sequence.
6. Account for `SEFM`/`SEPL` re-derivation of curve/PL and read back the
   observable policy state.
7. Enter `PROFILE` or `FIRMWARE`.

### 6.4 Any state to safety hold

1. Atomically block ordinary writes.
2. Record the trigger and sensor validity.
3. Execute the bounded safety/handback plan through the shared
   transaction owner.
4. Read back what is observable; record `CEFM`/`EPLE` separately from
   unobservable curve/PL state.
5. Enter `SAFETY_HOLD`; require explicit recovery conditions rather than
   silently returning to `SV_MANAGED`.

A safety operation may override normal policy, but it must not become an
uncoordinated second writer.

## 7. ABI and reporting requirements

- Distinguish requested state, last successfully applied state, and
  observed firmware state.
- Report `custom` when `CEFM`/`EPLE` do not match a published profile.
- Report `masked_by_fsl` (or equivalent explicit status) when `_FSL` masks
  the fan component of a profile; profile writes that would affect fan
  policy while `_FSL` is nonzero return `-EBUSY`.
- Distinguish observable policy readback from unobservable curve/PL
  writes. After `SEFM`/`SEPL`, report curve/PL as re-derived/unverified
  until the owner explicitly applies and can support the claim; never
  display stale intent as confirmed hardware state.
- Report `UNKNOWN` or degraded state after failed readback.
- Expose safety reason, last transition result, and relevant error
  counters.
- Do not expose `_FST[1]` as fan RPM; it is a setpoint on the tested
  CF-SV1-2.
- Keep vendor-specific ABI small, documented, and versioned where
  necessary. It remains an optional DKMS backend; upstream acceptance of
  a vendor control ABI is not a prerequisite for `sv`'s current
  fine-grained capabilities.
- Enumerate `/sys/class/platform-profile/` providers by `name`; do not
  hard-code the legacy path. The legacy aggregate interface
  `/sys/firmware/acpi/platform_profile*` is deprecated (removal intended
  after the 2028 LTS kernel, currently enabled by default with a one-time
  notice). With multiple providers, the legacy interface exposes only
  common choices, displays `custom` when providers differ, and applies a
  common write sequentially to all providers without rollback.
  Per-provider class devices are authoritative; `custom` cannot be
  written through the aggregate interface.
- Capability reporting for `sv`: upstream-only mode is explicitly
  reduced (telemetry + coarse profile); lack of the optional DKMS backend
  must not be presented as full PI/fine PL/curve control.

## 8. Required tests before dual-interface operation

### Concurrency and ownership

- profile write racing with `sv` fan write;
- profile write racing with `sv` PL write;
- profile write racing with watchdog expiry;
- profile write racing with thermal trip;
- profile write racing with suspend prepare;
- profile write while `_FSL` is nonzero: returns `-EBUSY`, does not change
  `_FSL`, and does not claim profile success;
- profile write when another upstream provider or uncoordinated writer is
  registered: rejected/fails closed;
- daemon crash during `TRANSITION`;
- ACPI failure after the first method in a multi-method transaction
  (`SEFM`/`SEPL`, `_FSL` changes, curve/PL sequences);
- repeated profile set to the already active profile;
- external profile change while `sv` is managed.

### State and recovery

- readback of all supported `CEFM`/`EPLE` combinations;
- unmapped `custom` state;
- `SEFM`/REFM overwrites custom `0x79` and `CEFM`/`EPLE` cannot reveal it;
- `SEPL`/REPL overwrites custom `0xCA`/`0xCB` and `CEFM`/`EPLE` cannot
  reveal it;
- failed readback yields `UNKNOWN`, not false success;
- resume always invalidates stale managed ownership and heartbeat;
- safety hold cannot be cleared by an ordinary profile write;
- module unload cancels work and attempts handback without
  use-after-free.

### Auto-load and upgrade guard

- upgrading to a kernel with v5/upstream provider does not auto-load
  `panasonic_ec`;
- `panasonic_laptop` built-in and module load-order cases are both
  covered;
- the gate fails closed when upstream presence cannot be positively
  ruled out;
- `sv` preflight/doctor refuses managed mode on a detected conflict and
  reports the conflict rather than silently switching backends;
- manual unsupported coexistence is documented as unsafe, not silently
  accepted.

### Regression tests

- `FIRMWARE` mode thermal trip still invokes the defined safety action;
- unknown RAPL power cannot leave the fan gate in an unsafe idle state;
- thermal-zone provider unregister cannot race a stale pointer
  dereference;
- `_FSL` release/reapply ordering remains correct around `SEFM`;
- PL reapplication ordering remains correct around `SEPL` and resume;
- profile class-device discovery and multi-provider legacy semantics do
  not cause `sv` to hard-code a single global path.

## 9. DKMS auto-load guard and blockers

### DKMS auto-load guard

The current package auto-loads `panasonic_ec` from `modules-load.d`. If a
future distro kernel contains v5 (or a later upstream writer), two
independent writers could be loaded at boot. Until shared kernel
ownership exists, packaging and module preflight must contain this:

1. **Boot/load gate:** ensure `panasonic_laptop` has been probed/loaded
   first, then inspect `/sys/class/platform-profile/*/name` (and any
   future explicit upstream ownership marker). If
   `panasonic-platform-profile` or another upstream Panasonic hardware
   owner is present, skip auto-loading `panasonic_ec`, report the
   conflict, and leave one stack in charge. If absence cannot be proven,
   fail closed. The final merged upstream code must be rechecked; an
   explicit marker is preferable to version/DMI guessing.
2. **Kernel-side recheck:** future `panasonic_ec` probe refuses with
   `-EBUSY` before any EC write if an upstream owner/provider is already
   registered. A future upstream owner must share the same ownership
   mechanism, because a probe check alone cannot stop an independently
   loaded writer arriving later.
3. **Userspace preflight:** `sv` refuses managed mode and reports the
   conflict; it does not auto-promote a reduced upstream backend or run
   both control paths.
4. **No auto-coexistence with unchanged v5:** v5 has no shared ownership
   token. A kernel carrying it unchanged and auto-loaded `panasonic_ec`
   are incompatible; an operator must explicitly choose one stack, never
   both.

### Blockers and disposition

| Item | Status | Required action |
|---|---|---|
| `SEFM`/`SEPL`/`EC88` cross-driver ownership | Open architectural blocker; v5 adds a separate `platform_driver` with no shared lock/state | One shared kernel-side owner before both write interfaces are enabled; same private operation layer, not merely the same `.c` file |
| `SEFM`/REFM overwrites `0x79`; `SEPL`/REPL overwrites `0xCA`/`0xCB` | Confirmed hardware behavior and documented current constraint | Explicit ordering/reapply rules in the owner; no false verification through `CEFM`/`EPLE`; tests cover unobservable overwrite |
| `_FSL` masks profile fan effect | Known hardware interaction; v5 neither checks nor releases `_FSL` | Coordinated profile write affecting fan policy returns `-EBUSY` while `_FSL` is nonzero; no silent release; report `masked_by_fsl` |
| Thermal work can write while `FIRMWARE` | Current behavior documented | Make safety priority explicit within the shared owner; no uncoordinated safety writer |
| Thermal-zone raw-pointer lifetime | Deferred kernel compatibility risk | Find a supported lifetime-safe API or redesign sensor acquisition |
| RAPL loss can leave fan gate idle | Historical userspace safety risk; fixed in current baseline with Load-gate fail-safe and regression test | Preserve regression coverage across future backend refactors |
| Profile patch merge status | In review as of 2026-12-29; no merge verified; v5 `Tested-by` corrected 2026-12-04 | Track upstream; do not advertise as merged. Do not treat v5's AC-only evidence as full validation |
| v5 evidence gaps | Tested AC-only, Debian 13 out-of-tree, sv off, PPD stopped/masked; 2 s2idle cycles; campaign used direct `acpi_call` | No claim for battery/AC transitions, active PPD, concurrent writers, coexistence with `panasonic_ec`, other BIOS/SKUs, stress, or mainline |
| DKMS auto-load on future kernels | Missing guard; blind `modules-load.d` can load both writers | Add fail-closed boot/load gate plus kernel probe recheck and `sv` preflight; test upgrade and load-order cases |
| Fine control upstream equivalence | No upstream standard interface for PI/fine PL/curve/manual `_FSL` | Keep those capabilities in optional DKMS backend; migrate only if an equivalent upstream interface exists; upstream vendor ABI acceptance is not a prerequisite |
| Secure Boot / MOK and new-kernel DKMS rebuild | Not fully validated in current evidence | Keep as deployment blockers, separate from source correctness |

## 10. Decision record template

Before implementation, record:

- chosen driver placement: extend `panasonic-laptop` or dedicated
  Panasonic CF-SV1 driver;
- confirmation that Strategy A/B is a true shared private operation
  layer with one lock and one ownership state, not merely co-located code
  or separate `platform_driver` instances;
- exact owner for each AML method and EC register;
- whether profile and `SV_MANAGED` are mutually exclusive or coordinated
  through one owner;
- exact safety override behavior;
- `_FSL` semantics: profile writes affecting fan policy return `-EBUSY`
  when nonzero; no silent release; release/restore behavior for explicit
  owner transitions;
- re-derivation behavior for `0x79` (`SEFM`/REFM) and `0xCA`/`0xCB`
  (`SEPL`/REPL and wake), including ordering and reapplication rules;
- failure and resume recovery behavior;
- DKMS auto-load guard behavior and future-kernel detection;
- ABI exposed to userspace and compatibility/version rules;
- how upstream-only reduced mode reports lost PI/fine-control
  capabilities;
- tests and hardware evidence required for each transition.

No implementation should proceed on the assumption that separate kernel
drivers automatically share EC locks or ownership.
