"""Follows the getting started page. `python3 tests/start.py` makes the app, does each step from `site/start.json`, and uses what comes out."""
import json,os,re,shutil,subprocess,sys,tempfile
from pathlib import Path
from playwright.sync_api import sync_playwright
from engine import PORTS,launch,result
ROOT=Path(__file__).resolve().parent.parent; PORT=4901+PORTS; B=f'http://127.0.0.1:{PORT}'; bad=[]
STEPS=json.loads((ROOT/'site/start.json').read_text()); KEEP=ROOT/'target/start'
def check(n,c,d=''): said,failed=result(n,c,d); print(said,flush=True); failed and bad.append(n)

def main(at):
    tool=ROOT/'target/debug/cargo-surface'; app=at/'shelf'; env={k:v for k,v in os.environ.items() if k not in ('OPEN','PUBLIC_HOST')}|{'CARGO_TARGET_DIR':str(KEEP),'CARGO_NET_OFFLINE':'true','PORT':str(PORT)}
    def run(*a,cwd=app): return subprocess.run([tool,*a],cwd=cwd,env=env,capture_output=True,text=True,timeout=300)
    where=re.search(r'repository = "(.*)"',(ROOT/'Cargo.toml').read_text())[1]; skill=(ROOT/'crates/cargo-surface/skill/SKILL.md').read_text(); check('the skill installs from the repository this is',STEPS['install'].replace('{from}',where) in skill)
    run(*STEPS['make'][0].split()[1:],'--path',ROOT,cwd=at); shutil.copy(ROOT/'Cargo.lock',app); check('the new app has a guide for agents',(app/'AGENTS.md').read_text().startswith('# Working with Surface') and '@AGENTS.md' in (app/'CLAUDE.md').read_text())
    kit=(ROOT/'crates/cargo-surface/skill/kit/SKILL.md').read_text(); run('skill'); check('both skills can be put in a project',all((app/f'.claude/skills/{n}/SKILL.md').read_text()==s for n,s in (('surface',skill),('surface-kit',kit))))
    check('and the new app has the one about the kit',(app/'KIT.md').read_text().startswith('# Make the kit your own') and 'KIT.md' in (app/'AGENTS.md').read_text())
    said=run('parts','dialog').stdout; check('a component says when to use it, with an example','Use it for a question' in said and '<Dialog.Trigger' in said and '## Takes' in said,said)
    for name,code in re.findall(r'```\w+ (app/ui/stages/\S+)\n(.*?)```',kit,re.S): (app/name).parent.mkdir(parents=True,exist_ok=True); (app/name).write_text(code)
    said=run('check'); told=run('parts','stages').stdout; check('the component the skill writes holds, and has its own guide',said.returncode==0 and 'which of a few named steps' in told and 'Being mended' in told,said.stdout+said.stderr+told)
    said=run('add','dialog'); held=run('check'); check('a component can be copied in and still holds',(app/'app/ui/dialog/dialog.view.html').exists() and (app/'app/ui/dialog/dialog.guide.md').exists() and held.returncode==0,said.stdout+said.stderr+held.stdout+held.stderr)
    b=STEPS['broken']; f=app/b['file']; good=f.read_text(); assert b['find'] in good; f.write_text(good.replace(b['find'],b['put'])); said=run('check'); f.write_text(good); told=(said.stdout+said.stderr).replace(str(app)+'/','')
    check('the mistake is told of in the words the page has',said.returncode!=0 and '\n'.join(b['says']) in told and b['says'],told)
    for e in STEPS['edits']:
        f=app/e['file']; was=f.read_text(); near=e.get('after') or e['before']; code='\n'.join(e['code'])+'\n'; assert was.count(near)==1,(e['file'],near); f.write_text(was.replace(near,near+code if 'after' in e else code+near))
    said=run('check'); check('the views hold after every step',said.returncode==0,said.stdout+said.stderr)
    for line in STEPS['release'][:1]: said=run(*line.split()[1:]); print('  '+said.stdout.strip().splitlines()[-1] if said.stdout else '')
    check('it makes a release',said.returncode==0,said.stdout+said.stderr)
    s=subprocess.Popen([KEEP/'debug/shelf','serve'],cwd=app,env=env,stdout=subprocess.PIPE,text=True); s.stdout.readline()
    try:
        with sync_playwright() as p:
            q=launch(p).new_page(); q.set_default_timeout(5000); q.goto(B); q.click('text=Kindred'); q.fill('[name=lent]','Priya'); q.click('text=Save'); q.wait_for_timeout(300); q.click('text=Reading list'); q.wait_for_selector('text=Lent to Priya'); check('and the new field does what the page says',q.locator('text=Lent to').count()==1)
    finally: s.terminate(); s.wait()

if __name__=='__main__':
    with tempfile.TemporaryDirectory(prefix='surface-start-') as t: main(Path(t).resolve())
    print('failed: '+', '.join(bad) if bad else 'every step of getting started works'); sys.exit(bool(bad))
