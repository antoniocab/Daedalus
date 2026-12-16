"""Black-box regression checks for per-project effort settings. Runs locally, without models."""
import concurrent.futures, json, pathlib, sqlite3, subprocess, sys, tempfile, threading

binary=pathlib.Path(sys.argv[1]).resolve()
with tempfile.TemporaryDirectory() as tmp:
    root=pathlib.Path(tmp)
    db=root/'effort.db'
    for name in ('a','b'):
        (root/name).mkdir()
    def invoke(*args,project='a'):
        proc=subprocess.run([binary,'--project',root/project,'--db',db,'effort',*args],capture_output=True,timeout=12,check=True)
        return json.loads(proc.stdout)
    def pair():
        d=invoke('show')['manual']
        return d['effort'],d['executor_effort']
    def write(which,value):
        return invoke('manual','--'+which,value)
    invoke('manual','--effort','high','--executor-effort','low')
    write('effort','medium')
    print('Cambio del principal:',pair(),flush=True)
    assert pair()==('medium','low'), 'se perdió el ejecutor'
    write('executor-effort','high')
    assert pair()==('medium','high'), 'se perdió el principal'
    scales=invoke('auto','--levels','medium,high,xhigh','--executor-levels','low,low,medium')
    assert scales['automatic'] and not invoke('manual')['automatic']
    assert pair()==('medium','high')
    assert invoke('auto')==scales
    invoke('manual','--profile')
    assert pair()==(None,None)
    assert invoke('show')['levels']==scales['levels']
    assert invoke('show')['executor_levels']==scales['executor_levels']
    other=invoke('show',project='b')
    assert other['manual']=={'effort':None,'executor_effort':None}
    print('OK · ambos sentidos, cambio de modo, restablecimiento, escalas y separación de proyectos')
    def simultaneous(*args):
        gate.wait(5)
        return write(*args)
    with concurrent.futures.ThreadPoolExecutor(2) as pool:
        for i in range(40):
            gate=threading.Barrier(2)
            invoke('manual','--profile')
            w1=pool.submit(simultaneous,'effort','high')
            w2=pool.submit(simultaneous,'executor-effort','medium')
            w1.result()
            w2.result()
            assert pair()==('high','medium'), (i,pair())
    assert invoke('show',project='b')==other
    with sqlite3.connect(db) as con:
        assert con.execute('pragma integrity_check').fetchone()==('ok',)
    print('OK · 40 pares de escrituras simultáneas, proyecto vecino sin cambios, integridad SQLite')
