#!/usr/bin/env python3
import argparse,json,os,signal,subprocess,time,datetime,sys,math,glob
# early stop (margin before hard limit to avoid thermal inertia overshoot) + hard emergency
ABS_SKIN=42.5; ABS_VR=51.5; ABS_DIE=89.0
HARD_SKIN=43.0; HARD_VR=52.0; HARD_DIE=90.0
HWMON_GLOB=os.environ.get('SV_HWMON_GLOB','/sys/devices/panasonic_ec/hwmon/hwmon*')
SV_BIN=os.environ.get('SV_BIN','/usr/bin/sv')
SV_JSON_TIMEOUT_S=float(os.environ.get('SV_JSON_TIMEOUT_S','2'))
MAX_SAMPLE_INTERVAL_S=float(os.environ.get('SV_MAX_SAMPLE_INTERVAL_S','5'))

def sv_json(*args, timeout=None):
    if timeout is None:
        timeout = SV_JSON_TIMEOUT_S
    try:
        r=subprocess.run([SV_BIN,*args,'--json'],capture_output=True,text=True,timeout=timeout)
    except subprocess.TimeoutExpired as e:
        return None, f'sv_timeout:{timeout}s'
    except Exception as e:
        return None, f'sv_exec_error:{e}'
    if r.returncode!=0:
        err=(r.stderr or r.stdout or '').strip()
        return None, err or f'sv_exit:{r.returncode}'
    try:
        return json.loads(r.stdout), None
    except Exception as e:
        return None, f'sv_json_decode:{e}'

def discover_hwmon():
    ds=sorted(glob.glob(HWMON_GLOB))
    matches=[]
    for d in ds:
        try:
            with open(os.path.join(d,'name')) as f:
                name=f.read().strip()
        except Exception:
            name=None
        if name == 'panasonic_ec':
            matches.append(d)
    if len(matches) == 1:
        return matches[0], None
    if len(matches) == 0:
        return None, f'hwmon_not_found:panasonic_ec:glob={HWMON_GLOB}:candidates={ds}'
    return None, f'hwmon_ambiguous:panasonic_ec:matches={matches}'

def read_hwmon(hwm):
    d={'pwm1':None,'pwm1_enable':None}
    if not hwm: return d
    for k in ('pwm1','pwm1_enable'):
        try:
            with open(os.path.join(hwm,k)) as f: d[k]=f.read().strip()
        except Exception:
            d[k]=None
    return d

def read_state():
    d,err=sv_json('status')
    if d is None:
        return None, err or 'state_read_failed'
    try:
        data=d['data']
        st=data['state']
        tel=data.get('telemetry',{})
        if not isinstance(st, dict):
            return None, 'state_not_object'
        if not isinstance(tel, dict):
            tel={}
        return (st, tel), None
    except Exception as e:
        return None, f'state_shape_error:{e}'

def temps_from(st):
    return st.get('skin_c'), st.get('vr_c'), st.get('die_c')

ALLOWED_CONTROL_MODES = {"pi", "auto_curve", "manual", "vendor"}

def control_state_stop_reason(st):
    phase = st.get('phase')
    ownership = st.get('ownership')
    mode = st.get('fan_control_mode')
    if phase != 'managed':
        return f'control_state:phase={phase}'
    if ownership != 'managed':
        return f'control_state:ownership={ownership}'
    if (not isinstance(mode, str)) or (mode not in ALLOWED_CONTROL_MODES):
        return f'control_state:fan_control_mode={mode}'
    return None

def _valid_temp(v):
    return (isinstance(v, (int, float)) and not isinstance(v, bool)
            and math.isfinite(float(v)) and -20.0 <= float(v) <= 150.0)

def temp_stop_reason(skin, vr, die):
    # Returns (reason, hard). reason is None when temps are safe/valid.
    if skin is None or vr is None or die is None:
        return f'missing_temps: skin={skin} vr={vr} die={die}', False
    if not (_valid_temp(skin) and _valid_temp(vr) and _valid_temp(die)):
        return f'invalid_temps: skin={skin!r} vr={vr!r} die={die!r}', False
    skin, vr, die = float(skin), float(vr), float(die)
    if skin>=HARD_SKIN or vr>=HARD_VR or die>=HARD_DIE:
        return f'hard: skin={skin} vr={vr} die={die}', True
    if skin>=ABS_SKIN or vr>=ABS_VR or die>=ABS_DIE:
        return f'absolute: skin={skin} vr={vr} die={die}', False
    return None, False

def kill_pgid(pgid):
    errors=[]
    for sig in (signal.SIGTERM, signal.SIGKILL):
        try:
            os.killpg(pgid, sig)
        except ProcessLookupError:
            pass
        except Exception as e:
            errors.append(f'killpg_sig{sig}:{pgid}:{e}')
        time.sleep(0.5)
    return errors

def pgid_alive(pgid):
    try:
        os.killpg(pgid, 0); return True
    except ProcessLookupError:
        return False
    except PermissionError:
        # Process exists but we cannot signal it; treat as alive (unsafe to declare clean).
        return True
    except OSError:
        # Unknown OS error: be conservative.
        return True

WORKER = r"""
import math, time, sys
end=time.monotonic()+int(sys.argv[1])
x=0.0001
while time.monotonic()<end:
    for i in range(200000):
        x=math.sin(x)*math.cos(x+0.1)+math.sqrt(abs(x)+1.1)
print(x)
"""

def start_load(workers, seconds):
    # Use python workers (stress-ng not required). Own PGID per worker for full cleanup.
    procs=[]
    pgids=[]
    try:
        for _ in range(workers):
            p=subprocess.Popen([sys.executable,'-c',WORKER,str(seconds+10)], preexec_fn=os.setsid,
                               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            procs.append(p)
            pgids.append(os.getpgid(p.pid))
        return procs, pgids
    except Exception as e:
        startup_errs=[]
        for pgid in pgids:
            startup_errs.extend(kill_pgid(pgid))
        # cover procs whose pgid wasn't recorded (e.g. getpgid failed)
        for p in procs:
            try:
                if p.poll() is None:
                    try:
                        os.killpg(os.getpgid(p.pid), signal.SIGKILL)
                    except Exception:
                        p.kill()
            except Exception as e2:
                startup_errs.append(f'proc_kill:{getattr(p,"pid",None)}:{e2}')
        for p in procs:
            try:
                p.wait(timeout=3)
            except Exception as e2:
                startup_errs.append(f'proc_wait:{getattr(p,"pid",None)}:{e2}')
        if startup_errs:
            print('STARTUP_CLEANUP_ERRORS '+json.dumps(startup_errs, ensure_ascii=False), file=sys.stderr, flush=True)
        # Attach structured info so main() can record partial startup state in results.
        e.start_load_procs = list(procs)
        e.start_load_pgids = list(pgids)
        e.start_load_cleanup_errors = list(startup_errs)
        raise

def _write_result(out, samples, summary, analysis):
    tmp = out + '.tmp'
    with open(tmp,'w') as f:
        for s in samples: f.write(json.dumps(s,ensure_ascii=False)+'\n')
        f.write('SUMMARY '+json.dumps(summary,ensure_ascii=False)+'\n')
        f.write('ANALYSIS '+json.dumps(analysis,ensure_ascii=False)+'\n')
    os.replace(tmp, out)

def main():
    ap=argparse.ArgumentParser()
    ap.add_argument('--workers',type=int,required=True)
    ap.add_argument('--seconds',type=int,required=True)
    ap.add_argument('--out',required=True)
    ap.add_argument('--tag',default='')
    args=ap.parse_args()
    if args.workers < 1 or args.workers > 32:
        print(f'INVALID workers={args.workers} (expected 1..32)', file=sys.stderr)
        sys.exit(2)
    if args.seconds < 1 or args.seconds > 86400:
        print(f'INVALID seconds={args.seconds} (expected 1..86400)', file=sys.stderr)
        sys.exit(2)
    max_samples = max(args.seconds + 120, 120)
    hwm,hwmon_err=discover_hwmon()
    procs=[]; pgids=[]; samples=[]; stop_reason=None; hard=False
    cleanup_errors=[]
    script_start=time.monotonic()
    load_start=None
    load_started_at=None
    preflight_elapsed_s=None
    last_progress_at=None
    load_deadline=None
    load_end=None
    stop = {'flag': False}
    def _stop(*_a):
        stop['flag'] = True
    signal.signal(signal.SIGTERM, _stop)
    signal.signal(signal.SIGINT, _stop)
    try:
        if hwmon_err:
            # Do not start load when hwmon is missing/ambiguous; record structured result.
            stop_reason = str(hwmon_err).split(':', 1)[0]
        if not stop_reason:
            # Read-only preflight: never start load on unsafe initial state.
            st_tel,st_err=read_state()
            preflight_elapsed_s=round(time.monotonic()-script_start,3)
            if st_tel is None:
                stop_reason=f'state_read_failed:{st_err or "state_read_failed"}'
            else:
                st,_tel=st_tel
                skin,vr,die=temps_from(st)
                ctrl = control_state_stop_reason(st)
                treason, thard = temp_stop_reason(skin, vr, die)
                if ctrl:
                    stop_reason = ctrl
                    hard = hard or thard
                elif treason:
                    stop_reason = treason
                    hard = hard or thard
        if not stop_reason:
            procs,pgids=start_load(args.workers,args.seconds)
            load_start=time.monotonic()
            load_deadline=load_start+args.seconds
            load_started_at=datetime.datetime.now().isoformat(timespec='seconds')
            preflight_elapsed_s=round(load_start-script_start,3)
            last_progress_at=load_start
        while not stop_reason:
            now=time.monotonic(); elapsed=now-load_start
            if now >= load_deadline:
                break
            if last_progress_at is not None and (now-last_progress_at) > MAX_SAMPLE_INTERVAL_S:
                stop_reason=f'sample_interval_exceeded:{round(now-last_progress_at,3)}s>{MAX_SAMPLE_INTERVAL_S}s'
                print('STOPLINE '+stop_reason, flush=True)
                break
            if stop['flag']:
                stop_reason='signal'
                print('STOPLINE signal', flush=True)
                break
            read_started=time.monotonic()
            st_tel,st_err=read_state()
            read_elapsed_s=round(time.monotonic()-read_started,3)
            hw=read_hwmon(hwm)
            row={'i':len(samples),'t':datetime.datetime.now().isoformat(timespec='seconds'),'elapsed_s':round(elapsed,3),'read_elapsed_s':read_elapsed_s,'tag':args.tag,'workers':args.workers,
                 'pwm1':hw.get('pwm1'),'pwm1_enable':hw.get('pwm1_enable')}
            if st_tel is None:
                row['error']=st_err or 'state_read_failed'
                stop_reason=f'state_read_failed:{row["error"]}'
            else:
                st,tel=st_tel
                skin,vr,die=temps_from(st)
                row.update({
                    'phase':st.get('phase'),'gate':st.get('fan_gate'),'power_w':st.get('power_w'),
                    'rapl_read_error':st.get('rapl_read_error'),'duty_pct':st.get('fan_duty_pct'),
                    'fan':st.get('fan'),'fan_target_c':st.get('fan_target_c'),'fan_kick_pct':st.get('fan_gate_kick_pct'),
                    'effective_tier':st.get('effective_tier'),'pl1_w':st.get('pl1_w'),'pl2_w':st.get('pl2_w'),
                    'no_turbo':st.get('no_turbo'),'skin_c':skin,'vr_c':vr,'die_c':die,
                    'drift_count':st.get('drift_count'),'errors':st.get('errors'),
                    'vendor_perf': tel.get('observed_vendor_perf') if isinstance(tel,dict) else None,
                    'ppd_maybe':st.get('ppd_maybe'),'on_battery':st.get('on_battery'),
                    'ownership':st.get('ownership'),
                    'fan_control_mode':st.get('fan_control_mode'),
                    'fan_gate_active':st.get('fan_gate_active'),
                })
                ctrl = control_state_stop_reason(st)
                treason, thard = temp_stop_reason(skin, vr, die)
                if treason and (treason.startswith('missing_temps:') or treason.startswith('invalid_temps:')):
                    row['error'] = 'missing_temps' if treason.startswith('missing_temps:') else 'invalid_temps'
                if ctrl:
                    stop_reason = ctrl
                    hard = hard or thard
                elif treason:
                    stop_reason = treason
                    hard = hard or thard
            last_progress_at=time.monotonic()
            samples.append(row)
            print(json.dumps(row, ensure_ascii=False), flush=True)
            if stop_reason:
                print('STOPLINE '+stop_reason, flush=True)
                break
            if read_elapsed_s > MAX_SAMPLE_INTERVAL_S:
                stop_reason=f'sample_interval_exceeded:read_elapsed_s={read_elapsed_s}s>{MAX_SAMPLE_INTERVAL_S}s'
                print('STOPLINE '+stop_reason, flush=True)
                break
            if stop['flag']:
                stop_reason='signal'
                print('STOPLINE signal', flush=True)
                break
            now=time.monotonic()
            if now >= load_deadline:
                break
            if len(samples) >= max_samples:
                stop_reason=f'max_samples_reached:{max_samples}'
                print('STOPLINE '+stop_reason, flush=True)
                break
            remaining = load_deadline - time.monotonic()
            if remaining <= 0:
                break
            time.sleep(min(1.0, remaining))
        load_end=time.monotonic() if load_start is not None else None
    except Exception as e:
        load_end=time.monotonic() if load_start is not None else load_end
        if getattr(e, 'start_load_cleanup_errors', None) is not None or getattr(e, 'start_load_procs', None) is not None:
            # Preserve partial startup info for evidence; start_load already attempted cleanup.
            procs = list(getattr(e, 'start_load_procs', procs))
            pgids = list(getattr(e, 'start_load_pgids', pgids))
            cleanup_errors.extend(list(getattr(e, 'start_load_cleanup_errors', [])))
            stop_reason = stop_reason or f'start_load_failed:{e}'
        else:
            stop_reason = stop_reason or f'exception:{e}'
            cleanup_errors.append(f'main_exception:{e}')
    finally:
        for pgid in pgids:
            cleanup_errors.extend(kill_pgid(pgid))
        for p in procs:
            try:
                p.wait(timeout=3)
            except Exception as e:
                cleanup_errors.append(f'wait:{getattr(p,"pid",None)}:{e}')
                try:
                    p.kill()
                    p.wait(timeout=1)
                except Exception as e2:
                    cleanup_errors.append(f'wait_kill:{getattr(p,"pid",None)}:{e2}')
        # final residual check
        for pgid in pgids:
            if pgid_alive(pgid):
                cleanup_errors.append(f'residual_pgid:{pgid}')
                try:
                    os.killpg(pgid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                except Exception as e:
                    cleanup_errors.append(f'residual_kill:{pgid}:{e}')
    worker_cleanup_elapsed_s=round(time.monotonic()-load_end,3) if load_end is not None else 0.0
    alive=any(pgid_alive(pgid) for pgid in pgids)
    settle_started_at=time.monotonic()
    time.sleep(2)
    st_tel,st_err=read_state()
    settle=None
    settle_err=None
    if st_tel:
        st,_=st_tel; skin,vr,die=temps_from(st)
        settle={'t':datetime.datetime.now().isoformat(timespec='seconds'),'skin_c':skin,'vr_c':vr,'die_c':die,'gate':st.get('fan_gate'),'power_w':st.get('power_w'),'phase':st.get('phase'),'duty_pct':st.get('fan_duty_pct')}
    else:
        settle_err=st_err
    settle_elapsed_s=round(time.monotonic()-settle_started_at,3)
    pwm1_zero_en2=[s['i'] for s in samples if s.get('pwm1')=='0' and s.get('pwm1_enable')=='2']
    total_elapsed_s=round(time.monotonic()-script_start,3)
    load_elapsed_s=(round(load_end-load_start,3) if (load_start is not None and load_end is not None) else 0.0)
    cleanup_elapsed_s=worker_cleanup_elapsed_s
    summary={
        'tag':args.tag,'workers':args.workers,
        'duration_s':args.seconds,
        'requested_duration_s':args.seconds,
        'preflight_elapsed_s':preflight_elapsed_s,
        'load_elapsed_s':load_elapsed_s,
        'total_elapsed_s':total_elapsed_s,
        'load_started_at':load_started_at,
        'worker_cleanup_elapsed_s':worker_cleanup_elapsed_s,
        'settle_elapsed_s':settle_elapsed_s,
        'cleanup_elapsed_s':cleanup_elapsed_s,
        'max_sample_interval_s':MAX_SAMPLE_INTERVAL_S,
        'sv_json_timeout_s':SV_JSON_TIMEOUT_S,
        'hwmon_path':hwm,'hwmon_error':hwmon_err,
        'samples':len(samples),'stop_reason':stop_reason,'hard':hard,
        'pgids':pgids,'pids':[getattr(p,'pid',None) for p in procs],'cleanup_ok':(not alive and not cleanup_errors),'pgid_alive':alive,'cleanup_errors':cleanup_errors,
        'max_skin': max((s.get('skin_c') for s in samples if s.get('skin_c') is not None), default=None),
        'max_vr': max((s.get('vr_c') for s in samples if s.get('vr_c') is not None), default=None),
        'max_die': max((s.get('die_c') for s in samples if s.get('die_c') is not None), default=None),
        'gate_values': sorted(set(str(s.get('gate')) for s in samples if s.get('gate'))),
        'fan_control_mode_values': sorted(set(str(s.get('fan_control_mode')) for s in samples if s.get('fan_control_mode') is not None)),
        'fan_control_mode_counts': {k: sum(1 for s in samples if str(s.get('fan_control_mode')) == k) for k in sorted(set(str(s.get('fan_control_mode')) for s in samples if s.get('fan_control_mode') is not None))},
        'fan_gate_active_values': sorted(set(str(s.get('fan_gate_active')) for s in samples if s.get('fan_gate_active') is not None)),
        'fan_gate_active_counts': {k: sum(1 for s in samples if str(s.get('fan_gate_active')) == k) for k in sorted(set(str(s.get('fan_gate_active')) for s in samples if s.get('fan_gate_active') is not None))},
        'power_w_nonnull': sum(1 for s in samples if s.get('power_w') is not None),
        'power_w_null': sum(1 for s in samples if s.get('power_w') is None),
        'max_power_w': max((s.get('power_w') for s in samples if s.get('power_w') is not None), default=None),
        'max_duty': max((s.get('duty_pct') for s in samples if isinstance(s.get('duty_pct'),int)), default=None),
        'tiers': sorted(set(str(s.get('effective_tier')) for s in samples if s.get('effective_tier'))),
        'vendor_seen': sorted(set(str(s.get('vendor_perf')) for s in samples)),
        'rapl_errors': sorted(set(str(s.get('rapl_read_error')) for s in samples)),
        'pwm1_values': sorted(set(str(s.get('pwm1')) for s in samples)),
        'pwm1_enable_values': sorted(set(str(s.get('pwm1_enable')) for s in samples)),
        'pwm1_zero_en2_count': len(pwm1_zero_en2),
        'pwm1_zero_en2_sample_is': pwm1_zero_en2[:20],
        'settle': settle,
        'settle_error': settle_err,
    }
    analysis={
        'pwm1_values': summary['pwm1_values'],
        'pwm1_enable_values': summary['pwm1_enable_values'],
        'pwm1_zero_en2_count': summary['pwm1_zero_en2_count'],
        'pwm1_zero_en2_sample_is': summary['pwm1_zero_en2_sample_is'],
        'vendor_seen': summary['vendor_seen'],
        'samples': summary['samples'],
    }
    try:
        _write_result(args.out, samples, summary, analysis)
    except Exception as e:
        print('WRITE_FAILED '+str(e), file=sys.stderr)
        raise
    print('SUMMARY '+json.dumps(summary,ensure_ascii=False))
    print('ANALYSIS '+json.dumps(analysis,ensure_ascii=False))
    print('WROTE '+args.out)
    if stop_reason: sys.exit(2)
if __name__=='__main__':
    main()
