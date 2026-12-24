"""Checks for the site and the examples served as one. `python3 tests/site.py` opens every page the tour explains and uses the overview."""
import json,os,re,subprocess,sys,tempfile
from pathlib import Path
from playwright.sync_api import sync_playwright
from engine import NAME,PORTS,faults,launch,result
ROOT=Path(__file__).resolve().parent.parent; PORT=4871+PORTS; B=f'http://127.0.0.1:{PORT}'; bad=[]
def check(n,c,d=''): said,failed=result(n,c,d); print(said,flush=True); failed and bad.append(n)
TOUR=[json.loads(f.read_text()) for f in sorted((ROOT/'site/tour').glob('*.json'))]

def use(b):
    errs=[]
    def person(path,**k):
        q=b.new_context(**({'viewport':{'width':1280,'height':800}}|k)).new_page(); q.set_default_timeout(6000); q.on('pageerror',lambda e: errs.append(f'{q.url} {e}')); q.on('console',lambda m: m.type=='error' and errs.append(f'{q.url} {m.text}')); q.goto(B+path); return q
    q=person('/'); q.wait_for_function("()=>document.querySelector('[data-part=weight]')?.textContent.includes('kB')")
    check('the overview says what each section weighs and unlocks',q.locator('main li meter').count()==len(TOUR)-2,q.locator('main li meter').count())
    log=lambda: q.locator('[aria-label="Fetched since you arrived"] li[data-came]').all_inner_texts()
    q.click('text=Unfold this'); q.wait_for_timeout(150); q.wait_for_timeout(300); fold=log()
    q.click('text=Open a menu'); q.wait_for_selector('[data-for=menu][data-came]'); said=log()
    check('the list shows what a menu fetched, and a fold fetched nothing',len(fold)==1 and '0 B' in fold[0] and 'pop-menu' in said[0] and '0 B' in said[1],str((fold,said)))
    q.keyboard.press('Escape'); q.click('text=Ask the server'); q.wait_for_selector('#hello >> text=Drawn at'); q.wait_for_timeout(300); check('and the server’s answer','/hello' in log()[1],str(log())); q.keyboard.press('Escape')
    tall=q.evaluate("document.querySelector('byte-log').offsetHeight"); asked=[]; q.on('request',lambda r: asked.append(r.url.replace(B,'')))
    for _ in range(3):
        for to in ('main >> text=How it works','#sites li a >> nth=0'): q.hover(to); q.wait_for_timeout(250)
    pages=[a for a in asked if '_format=patch' in a]; check('a link pointed at again and again is asked for once',len(pages)==len(set(pages))>1,str(pages))
    check('and the list is no taller for it',q.evaluate("document.querySelector('byte-log').offsetHeight")==tall and 'page' in log()[-1],str(log()))
    q.click('main nav >> text=Measures'); q.wait_for_url('**/measures'); q.click('text=Draw it 1,000 times'); q.wait_for_selector('#drawn >> text=pages a second',timeout=20000); check('the server draws a page a thousand times and says how long it took','seconds' in q.inner_text('#drawn'))
    plain=person('/measures',java_script_enabled=False); plain.click('text=Draw it 1,000 times'); check('and does so with no script','pages a second' in plain.inner_text('#drawn'))
    q.goto(B+'/'); spots=[q.locator(f'main nav >> text={x}').bounding_box() for x in ('Measures','Framework')]
    for s in spots: q.mouse.move(s['x']+5,s['y']+5); q.wait_for_timeout(300)
    q.mouse.click(s['x']+5,s['y']+5); q.wait_for_url('**/framework'); q.mouse.click(spots[0]['x']+5,spots[0]['y']+5); q.wait_for_timeout(700); check('a press straight after a move is not lost',q.url.endswith('/measures'),q.url)
    q.click('[popovertarget=dock-sites]'); names=q.locator('#dock-sites strong').all_inner_texts(); check('the bar lists every site',sorted(names)==sorted(t['name'] for t in TOUR),str(names))
    q.click('#dock-sites >> text=Workshop'); q.wait_for_load_state(); check('and moves between them',q.url.startswith(B+next(t['href'] for t in TOUR if t['site']=='workshop')),q.url)
    q.wait_for_selector('#dock-sites:popover-open'); check('it is still open there',True)
    q.goto(B+'/jobs'); q.click('[popovertarget=dock-about]'); q.wait_for_selector('#dock-notes nav a'); q.evaluate("window.shut=0,document.getElementById('dock-about').addEventListener('toggle',e=>{if(e.newState=='closed')window.shut++})"); q.click('#dock-notes nav a >> nth=1'); q.wait_for_url('**/jobs/j1'); q.wait_for_selector('#dock-notes nav a[aria-current=page] >> text="Job"'); check('and never shuts while the page behind it changes',q.evaluate('window.shut')==0 and q.locator('#dock-about:popover-open').count()==1)
    r=person('/'); lost,mute,silent,wide=[],[],[],[]
    for t in TOUR:
        for s in t['stops']:
            path=s.get('href') or s['path']; answer=r.goto(B+path)
            if answer.status!=200: lost.append(f'{path} {answer.status}'); continue
            s['notes'] or mute.append(s['path'])
            if not r.locator('site-dock').count(): silent.append(f'{r.url} has no bar'); continue
            r.click('[popovertarget=dock-about]')
            try: r.wait_for_selector(f"#dock-notes >> text={s['name']}",timeout=4000)
            except Exception: silent.append(f"{r.url.replace(B,'')} says {r.inner_text('#dock-notes')[:60]}")
            r.evaluate("document.getElementById('dock-about').hidePopover()")
            over=r.evaluate('document.documentElement.scrollWidth-innerWidth'); over>0 and wide.append((path,over))
    check('every page the tour names can be reached',not lost,str(lost)); check('each has its own notes',not silent and not mute,str((silent,mute))); check('none is wider than its screen',not wide,str(wide))
    check('no other site may put these in a frame',"frame-ancestors 'none'" in r.request.get(B+'/measures').headers['content-security-policy'])
    m=person('/jobs',viewport={'width':390,'height':800}); m.click('[popovertarget=dock-sites]'); m.click('#dock-sites >> text=Pressure'); m.wait_for_url('**/board*'); m.wait_for_selector('site-dock'); m.wait_for_timeout(600); check('on a phone, where it would cover the page, it closes',m.locator('#dock-sites:popover-open').count()==0)
    m=person('/',viewport={'width':390,'height':800}); m.wait_for_selector('site-dock'); check('the overview fits a phone',m.evaluate('document.documentElement.scrollWidth-innerWidth')<=0)
    kit(b,person)
    ground="getComputedStyle(document.body).backgroundColor"; lit=lambda q: q.evaluate("getComputedStyle(document.documentElement).colorScheme")
    for device in ('light','dark'):
        other={'light':'dark','dark':'light'}[device]; q=person('/start',color_scheme=device); own=q.evaluate(ground); q.click('[popovertarget=dock-look]'); q.wait_for_function("()=>document.querySelector('#dock-look').matches(':popover-open')")
        q.check(f'#dock-look input[value={other}]'); q.wait_for_timeout(300); check(f'on a {device} device, {other} can be chosen',lit(q)==other and q.evaluate(ground)!=own,lit(q))
        seen=[]; q.route('**/assets/app.*.css',lambda r: (seen.append(q.evaluate('document.documentElement.dataset.scheme||""')),r.continue_()))
        for path in ('/framework','/jobs','/board','/kit'):
            seen.clear(); q.goto(B+path); check(f'{path} is {other} before its styles arrive',seen and set(seen)=={other} and lit(q)==other,str((seen,lit(q))))
        q.unroute('**/assets/app.*.css'); q.wait_for_function("()=>document.querySelector('#dock-look :checked')?.value"); check('the bar shows the choice on another page',q.input_value('#dock-look :checked')==other)
        two=q.context.new_page(); two.goto(B+'/'); check('a new tab has it too',lit(two)==other); two.close()
        q.click('[popovertarget=dock-look]'); q.check('#dock-look input[value=""]'); q.wait_for_timeout(200); q.goto(B+'/start'); check('and the device can decide again',q.evaluate(ground)==own and not q.evaluate("document.documentElement.dataset.scheme"))
    plain=[r.request.get(B+'/start',headers={'cookie':c}).text() for c in ('scheme=dark','scheme=light')]; check('a page kept for everyone is the same whoever asks',plain[0]==plain[1] and 'data-scheme=' not in plain[0])
    check('no page has an error',not faults(errs),'\n'.join(errs[:6]))

def kit(b,person):
    q=person('/',viewport={'width':1280,'height':800}); tall=lambda: q.evaluate("document.querySelector('day-pick').getBoundingClientRect().height"); q.wait_for_timeout(1000)
    got=q.evaluate("performance.getEntriesByType('resource').some(e=>e.name.includes('/day-pick'))"); was=tall(); q.locator('day-pick').scroll_into_view_if_needed() if was else None; q.wait_for_selector('day-pick button[value]'); check('the calendar loads when it is scrolled to',not got); check('and the page does not jump for it',abs(tall()-was)<1,(was,tall()))
    q=person('/kit'); box=q.locator('textarea[name=source]'); good=box.input_value(); tried=q.locator('#tried'); check('the first example was checked before anyone came','Checked and drawn' not in tried.inner_text() and 'The Tide Tables' in tried.inner_text(),tried.inner_text())
    def put(text): box.fill(text)
    put(good.replace('tone="good"','tone="purple"')); q.wait_for_selector('#tried[data-wrong=true]'); check('a tone that is not there is refused, with its line',"purple" in tried.inner_text() and 'Line 4' in tried.inner_text(),tried.inner_text())
    put(good.replace('<Switch','<Swich').replace('</Switch','</Swich')); q.wait_for_selector('#tried >> text=Swich'); check('a misspelt component is refused with a guess','Switch' in tried.inner_text(),tried.inner_text())
    put(good.replace('The Tide Tables','Snow Diaries')); q.wait_for_selector('#tried h3 >> text=Snow Diaries'); check('a change that holds is checked and drawn',tried.get_attribute('data-wrong')=='false' and 'Checked and drawn' in tried.inner_text(),tried.inner_text())
    tried.locator('text=Borrow').first.click(); q.wait_for_selector('#tried dialog[open]'); q.keyboard.press('Escape'); tried.locator('[aria-label=More]').click(); q.wait_for_function("()=>document.querySelector('#tried [name=copies]').value==='2'"); check('and what was drawn works',True)
    check('it has its icons',q.evaluate("async()=>{const u=[...document.querySelectorAll('#tried use')].map(x=>x.getAttribute('href'));const t=await(await fetch(u[0].split('#')[0])).text();return u.length>0&&u.every(x=>t.includes(`id=\"${x.split('#')[1]}\"`))}"))
    put('<b onclick="x()">a</b><script>x()</script>'); q.wait_for_selector('#tried[data-wrong=true]'); check('a script is refused','<script' not in q.evaluate("document.getElementById('tried').innerHTML"))
    q.click('text=Put it back'); q.wait_for_selector('#tried h3 >> text=The Tide Tables'); check('it can be put back',box.input_value()==good)
    plain=person('/kit/chip',java_script_enabled=False); plain.fill('textarea',"<Chip tone=\"purple\">x</Chip>"); plain.evaluate('document.forms[0].submit()') if NAME=='firefox' else plain.click('noscript button'); plain.wait_for_selector('#tried[data-wrong=true]'); check('it checks with no script, and keeps what was typed','purple' in plain.inner_text('#tried') and 'purple' in plain.input_value('textarea'))
    names=q.eval_on_selector_all('main dl a','a=>a.map(x=>x.getAttribute("href"))'); blank,over,lost=[],[],[]
    r=person('/kit',viewport={'width':390,'height':800})
    for n in names:
        if r.goto(B+n).status!=200: lost.append(n); continue
        shown=r.evaluate("(document.querySelector('#tried .shown,#tried > div')||document.querySelector('iframe'))?.getBoundingClientRect().height||0"); shown>8 or blank.append((n,shown))
        wide=r.evaluate('document.documentElement.scrollWidth-innerWidth'); wide>0 and over.append((n,wide))
        text=r.request.get(f'{B}{n}?_format=md'); (text.ok and 'Use it for' in text.text() and '## Takes' in text.text()) or lost.append(n+' as markdown')
    check(f'each of the {len(names)} components has a page and a guide as markdown',len(names)>40 and not lost,str(lost)); check('each shows its example',not blank,str(blank)); check('none is wider than a phone',not over,str(over))
    ids=lambda: r.eval_on_selector_all('main [id]','a=>{const c={};a.forEach(x=>c[x.id]=(c[x.id]||0)+1);return Object.keys(c).filter(k=>c[k]>1)}')
    twice=[]
    for n in names: r.goto(B+n); ids() and twice.append((n,ids()))
    check('no page has one id twice',not twice,str(twice))
    q.goto(B+'/kit/picker'); q.click('#tried input[placeholder]'); q.keyboard.type('chl'); q.wait_for_selector('#readers-list >> text=Chloé Martin'); check('the picker asks the server',True)
    q.goto(B+'/kit/hover-card'); q.hover('#tried >> text=Ana Ruiz'); q.wait_for_selector('#person-ana >> text=winter shelf'); q.goto(B+'/kit/late'); q.wait_for_selector('#totals >> text=1,284'); q.goto(B+'/kit/more'); q.wait_for_selector('#loans >> text=Salt and Timber'); check('and so do the card, the late part and the long list',q.locator('#loans li').count()==14,q.locator('#loans li').count())
    q.goto(B+'/kit/notices'); q.click('text=Save the list'); q.wait_for_selector('text=List saved'); q.goto(B+'/kit/finder'); q.click('text=Find a component >> nth=0'); q.wait_for_selector('#palette-list >> text=DateRange'); q.keyboard.type('daterange'); q.keyboard.press('Enter'); q.wait_for_url('**/kit/date-range'); check('a notice shows, and the finder goes somewhere',True)
    q.goto(B+'/kit/sent'); q.set_input_files('input[type=file]',{'name':'a.png','mimeType':'image/png','buffer':b'x'*40000}); q.click('#tried >> text=Send'); q.wait_for_selector('#arrived >> text=40 kB arrived'); check('a file is counted',True)
    q.goto(B+'/kit/leave'); f=q.frame_locator('iframe'); f.locator('textarea').fill('hello'); f.locator('text=Go to another page').click(); f.locator('dialog[open] >> text=Leave without saving?').wait_for(); f.locator('dialog >> text=Stay').click(); check('a form asks before it is left',f.locator('textarea').input_value()=='hello')
    q.goto(B+'/kit/classes'); dull=q.eval_on_selector_all('main dt',"a=>a.map(x=>x.textContent).filter(c=>![...document.styleSheets].some(s=>[...s.cssRules].some(function f(r){return r.selectorText?.split(',').some(y=>y.trim()==='.'+CSS.escape(c))||[...(r.cssRules||[])].some(f)})))"); check('the stylesheet has every layout class',not dull,str(dull))

def main(at):
    env={k:v for k,v in os.environ.items() if k not in ('OPEN','PUBLIC_HOST')}|{'PORT':str(PORT),'SURFACE_BUILD':str(at/'build'),'SURFACE_STORE':str(at/'store')}
    exe=ROOT/'target/debug/site'; subprocess.run([exe,'build'],env=env,check=True,capture_output=True)
    s=subprocess.Popen([exe,'serve'],env=env,stdout=subprocess.PIPE,text=True); s.stdout.readline()
    try:
        with sync_playwright() as p: b=launch(p); use(b); b.close()
    finally: s.terminate()

if __name__=='__main__':
    with tempfile.TemporaryDirectory(prefix='surface-site-') as t: main(Path(t))
    print('failed: '+', '.join(bad) if bad else 'every site check passes'); sys.exit(bool(bad))
