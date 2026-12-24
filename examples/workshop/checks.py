"""Checks for the workshop. `python3 examples/workshop/checks.py` runs them against `target/debug/workshop`."""
import os,shutil,subprocess,sys,tempfile
from pathlib import Path
from playwright.sync_api import sync_playwright
ROOT=Path(__file__).resolve().parents[2]; sys.path.insert(0,str(ROOT/'tests'))
from engine import NAME,PORTS,faults,launch,result
PORT=int(os.environ.get('PORT',4833+PORTS)); B=f'http://127.0.0.1:{PORT}'; bad=[]
def check(n,c,d=''): said,failed=result(n,c,d); print(said,flush=True); failed and bad.append(n)

def typed(q,at,words):
    """Firefox sends no change event for what `fill` puts in a field."""
    q.fill(at,''); q.locator(at).press_sequentially(words)

def answer(q):
    """Fills in what a finished job needs."""
    q.check('[name="approval.agreed"]'); typed(q,'[name="approval.signed_by"]','Ida Example'); q.select_option('[name="treatment.conservator"]','bram'); q.check('[name="treatment.kind"][value=object]'); q.check('[name="treatment.photographed"]'); q.select_option('[name="treatment.reason"]','loan'); q.check('[name="treatment.matches"]')
    typed(q,'[name="treatment.pieces"]','3'); typed(q,'[name="treatment.loose"]','4'); q.check('[name="treatment.damage"][value=no]'); typed(q,'[name="treatment.plan.r1.task"]','Glue the funnel'); q.check('[name="treatment.told"][value=none]'); q.check('[name="treatment.declared"]')

def run(b):
    errs=[]
    def person(**k):
        c=b.new_context(**({'viewport':{'width':1280,'height':900}}|k)); q=c.new_page(); q.set_default_timeout(5000)
        q.on('console',lambda m:m.type=='error' and '422' not in m.text and errs.append(f'{m.text} {m.location["url"]}')); q.on('pageerror',lambda e:errs.append(f'{e} {q.url}')); return q
    said=lambda n: q.inner_text(f'output[name="treatment.{n}"]')
    q=person(); q.goto(B); q.click('text=Tin steamboat'); q.wait_for_url('**/jobs/j1'); q.wait_for_selector('#job'); q.wait_for_timeout(300)
    q.select_option('[name="treatment.conservator"]','noor'); q.wait_for_function("()=>document.querySelector('output[name=\"treatment.bench\"]').value==='Long table'"); check('an answer fills in what is worked out from it',said('bench')=='Long table')
    q.check('[name="treatment.kind"][value=textile]'); q.wait_for_selector('#treatment-textile',state='attached'); q.check('[name="treatment.light_known"][value=yes]'); q.wait_for_selector('[name="treatment.light"]'); typed(q,'[name="treatment.light"]','5000'); q.keyboard.press('Tab'); q.wait_for_selector('text=Enter 1000 or less.'); check('a choice brings the questions that depend on it, and a wrong answer says why',True)
    q.check('[name="treatment.kind"][value=object]'); q.wait_for_selector('#treatment-textile',state='detached'); check('and takes them away again',True)
    q.click('text=Add a step'); q.wait_for_selector('text=Step 2'); q.click('[aria-label="Remove Step 1"]'); q.wait_for_selector('text=Step 2',state='detached'); check('steps are added and removed',q.locator('h3:text-is("Step 1")').count()==1)
    typed(q,'[name="treatment.pieces"]','12'); q.keyboard.press('Tab'); q.wait_for_timeout(300); q.click('a[aria-label=Alerts]'); q.wait_for_selector('aside >> text=Ten or more pieces'); check('the answers raise an alert',q.locator('aside .alerts_alert').count()==3,q.inner_text('aside'))
    q.click('aside button:text-is("Add") >> nth=0'); q.fill('#tool [name]','42'); q.click('#tool button:text-is("Save")'); q.wait_for_selector('#tool >> text=such as 1931.42'); q.fill('#tool [name]','1931.42'); q.click('#tool button:text-is("Save")'); q.wait_for_selector('text=Register updated'); q.wait_for_timeout(300); check('a missing number is refused, then saved from a dialog',q.locator('aside .alerts_alert').count()==2 and not q.locator('#tool').is_visible())
    q.click('a[aria-label=Notes]'); q.fill('aside textarea','Funnel is loose'); q.click('text=Add note'); q.wait_for_selector('aside article:has-text("Funnel is loose")'); check('a note is added beside the form, which keeps its answers',q.input_value('[name="treatment.pieces"]')=='12')
    q.click('button[aria-label="Look again"]'); q.fill('#tool input[type=date]','2001-02-03'); q.click('text=Add to the diary'); q.wait_for_selector('text=Choose a day after today.'); q.fill('#tool input[type=date]','2090-02-03'); q.click('text=Add to the diary'); q.wait_for_selector('text=Added to the diary'); check('a day in the past is refused where it was typed',True)
    q.click('button[aria-label=Print]'); q.wait_for_selector('[role=menuitem]:visible'); check('a menu is filled when it is opened',q.locator('[role=menuitem]:visible').all_inner_texts()[0].strip()=='Treatment plan')
    s=person(); s.goto(f'{B}/jobs/j3'); s.wait_for_timeout(300); late=[]; s.route('**/draft?*',lambda r: late.append(r) if not late else r.continue_()); s.check('[name="approval.agreed"]')
    for _ in range(40):
        if late: break
        s.wait_for_timeout(50)
    s.select_option('[name="treatment.conservator"]','bram'); late[0].continue_(); s.wait_for_timeout(700); check('a choice made while an answer is on its way is kept',s.input_value('[name="treatment.conservator"]')=='bram' and s.inner_text('output[name="treatment.bench"]')=='Fume hood',s.input_value('[name="treatment.conservator"]'))
    q.goto(f'{B}/jobs/j2'); q.wait_for_timeout(300); answer(q); q.keyboard.press('Tab'); q.wait_for_function("()=>!document.querySelector('.stage_bar [formaction]').disabled"); check('it can be finished once everything needed is answered',said('all')=='7',said('all'))
    q.click('.stage_bar [formaction]'); q.wait_for_selector('#complete[open]'); q.click('#complete >> text=Stay here'); shut=q.is_disabled('[name="treatment.pieces"]'); q.click('button[name=unlock][value=treatment]'); q.wait_for_function("()=>!document.querySelector('[name=\"treatment.pieces\"]').matches(':disabled')"); typed(q,'[name="treatment.pieces"]','9'); q.keyboard.press('Tab'); q.wait_for_timeout(300); q.click('button[name=lock]'); q.wait_for_selector('button[name=unlock][value=treatment]'); check('a finished job is locked, opens for changes, and goes back to what was sent',shut and q.input_value('[name="treatment.pieces"]')=='3')
    if NAME!='firefox':
        n=person(java_script_enabled=False); n.goto(f'{B}/jobs/j3'); n.fill('[name="treatment.pieces"]','5'); n.click('text=Add a step'); check('with no script the form is a page like any other',n.input_value('[name="treatment.pieces"]')=='5' and n.locator('text=Step 2').count()==1,n.url)
    broad=[]; p=person()
    for w in (320,390,820,1280):
        p.set_viewport_size({'width':w,'height':800})
        for a in ('/jobs','/jobs/j1','/jobs/j1?panel=files'): p.goto(B+a); p.wait_for_timeout(120); over=p.evaluate('document.documentElement.scrollWidth-innerWidth'); over>0 and broad.append((w,a,over))
    check('no page is wider than its screen',not broad,str(broad)); check('no page error',not faults(errs),str(errs[:3]))

if __name__=='__main__':
    at=Path(tempfile.mkdtemp(prefix='surface-workshop-')); exe=ROOT/'target/debug/workshop'; env={k:v for k,v in os.environ.items() if k not in ('OPEN','PUBLIC_HOST')}|{'SURFACE_BUILD':str(at/'build'),'SURFACE_STORE':str(at/'store'),'PORT':str(PORT)}
    subprocess.run([exe,'build'],env=env,check=True,stdout=subprocess.DEVNULL); s=subprocess.Popen([exe,'serve'],env=env,stdout=subprocess.PIPE,text=True); s.stdout.readline()
    try:
        with sync_playwright() as p: b=launch(p); run(b); b.close()
    finally: s.terminate(); s.wait(); shutil.rmtree(at,ignore_errors=True)
    print('failed: '+', '.join(bad) if bad else 'every workshop check passes'); sys.exit(bool(bad))
