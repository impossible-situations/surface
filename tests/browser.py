"""Browser checks. `python3 tests/browser.py` starts a server for each section and runs them side by side."""
import json,os,random,re,subprocess,sys,time,urllib.error,urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from playwright.sync_api import sync_playwright
from engine import MANY,NAME,PORTS,clipboard,front,launch,phone,result,stopped
ROOT=Path(__file__).resolve().parent.parent
PORT=int(os.environ.get('PORT','4400')); B=f'http://127.0.0.1:{PORT}'
def render(n,m):
    return urllib.request.urlopen(urllib.request.Request(f'{B}/render/{n}',json.dumps(m).encode(),{'sec-fetch-site':'same-origin'})).read().decode()
R=random.Random(7)
W=['','iss',' sub ','tier','a<b&"c"','store.code','\u00a0iss','ünï']
rid=lambda: str(R.randrange(12))
def uniq(f,n):
    s={}
    for _ in range(R.randrange(n)): x=f(); s[x['id']]=x
    return list(s.values())
pair=lambda: dict(id=rid(),key=R.choice(W),value=R.choice(W))
rule=lambda: dict(id=rid(),claim=R.choice(W),kind=R.choice(['const','from','from_map']),value=R.choice(W),**{'from':R.choice(W)},pairs=uniq(pair,4))
G=['authorization_code','refresh_token','client_credentials']
client=lambda: dict(title='Reader portal',reserved=['iss','sub'],grant_types=G,draft=dict(name=R.choice(W),public=R.random()<.5,auth=R.choice(['client_secret_basic','private_key_jwt']),grants=[g for g in G if R.random()<.5],id_token_on_refresh=R.random()<.5,rules=uniq(rule,6),error=R.choice(['','No'])))
build=lambda: dict(id=rid(),service=R.choice(W),version='1',change='',config=R.random()<.5)
ship=lambda: dict(title='New ship',zone='Sydney',ship=dict(zone='Australia/Sydney',placement=R.choice(['test','live_north','live_south']),reason=R.choice(W),scheduled=R.random()<.5,at='',builds=uniq(build,7),error=R.choice(['','No'])))
NORM='''(root)=>{const f=n=>{if(n.nodeType===3)return n.data;if(n.nodeType!==1)return '';if(n.localName==='template'||n.localName==='script')return '';
 const a=[...n.attributes].filter(x=>!['value','checked','selected','data-l','data-unsaved','data-island','data-load'].includes(x.name)).map(x=>x.name+'='+x.value).sort().join('|');
 const p=n.localName==='input'?(n.type==='checkbox'?'c'+n.checked:'v'+n.value):n.localName==='select'||n.localName==='textarea'?'v'+n.value:'';
 return '<'+n.localName+' '+a+' '+p+'>'+(n.localName==='textarea'?[]:[...n.childNodes]).map(f).filter(Boolean).join('')+'</>'};return f(root)}'''
ok=[];bad=[]
def check(n,c,d=''): said,failed=result(n,c,d); print(said,flush=True); failed and bad.append(n)

def parity(b,ctx,pg,errs,which):
    for name,gen in ((which,{'client':client,'ship-live':ship}[which]),):
        pg.goto(f"{B}/{name.replace('-','/')}"); pg.wait_for_timeout(200)
        n=150; miss=0; first=''
        pg.evaluate("()=>import('@surface/core').then(m=>{window.L=m})")
        for i in range(n):
            x,y=gen(),gen()
            hx,hy=render(name,x),render(name,y)
            pg.evaluate('''([sy])=>{const el=document.querySelector('[data-live]');L.views.get(el)(sy)}''',[hy.split('<script type="application/json">')[1].split('</script>')[0].replace('&lt;','<')])
            got=pg.evaluate(NORM.replace('(root)=>{','()=>{const root=document.querySelector("[data-live]");'))
            pp=pg.context.new_page() if i==0 else pp
            pp.set_content('<!doctype html><body>'+hy)
            want=pp.evaluate(NORM.replace('(root)=>{','()=>{const root=document.querySelector("[data-live]");'))
            if got!=want:
                miss+=1
                if not first:
                    k=next((i for i,(a,c) in enumerate(zip(got,want)) if a!=c),0); first=f'\n GOT {got[max(0,k-80):k+120]}\nWANT {want[max(0,k-80):k+120]}'
        pp.close()
        check(f'parity {name}: browser reaches the server\'s DOM for {n} random states',miss==0,f'{miss} differ {first}')

def forms(b,ctx,pg,errs):
    pg.goto(f'{B}/client'); pg.wait_for_timeout(200)
    pg.click('text=Add claim rule'); pg.locator('.client_rule').nth(2).locator('input').first.type('iss')
    check('typed claim shows its warning in the browser',pg.locator('.client_rule').nth(2).locator('[role=alert].field_error').count()==1)
    check('caret stays in the field while rows update',pg.evaluate('document.activeElement.value')=='iss')
    pg.locator('.client_rule').nth(2).locator('select').select_option('from_map'); pg.locator('.client_rule').nth(2).locator('text=Add mapping').click()
    check('nested row appears',pg.locator('.client_rule').nth(2).locator('[aria-label="Remove mapping"]').count()==1)
    pg.check('input[value=client_credentials]'); pg.check('input[name=public]')
    check('the .ts function drops the grant when the client is public',not pg.is_checked('input[value=client_credentials]') and pg.locator('select[name=auth]').is_disabled())
    check('form is marked unsaved',pg.get_attribute('#client','data-unsaved')=='yes')
    stopped(pg,'nav a[href="/ship"]')
    check('leaving with changes asks first',pg.locator('dialog[data-leave]').evaluate('d=>d.open') and '/client' in pg.url)
    pg.click('text=Stay')
    pg.fill('input[name=name]','taken'); pg.evaluate('window.__same=document.querySelector("#client")'); pg.locator('input[name=name]').press('Enter'); pg.wait_for_timeout(250)
    check('a refusal keeps the DOM, the focus and what was typed',pg.locator('main .alert_root').inner_text().startswith('That name') and pg.evaluate('window.__same===document.querySelector("#client")&&document.activeElement.name==="name"') and pg.locator('.client_rule').count()==3)
    pg.fill('input[name=name]','slow'); pg.evaluate('()=>{const b=document.querySelector("main button[type=submit]");b.click();b.click();b.click()}')
    pg.wait_for_timeout(100); st=pg.get_attribute('#client','data-state'); pg.wait_for_timeout(700)
    log=[l for l in json.loads(urllib.request.urlopen(f'{B}/log').read()) if 'client' in l]; last=log[-1]['client']
    check('three presses send one request, marked pending',st=='pending' and len([l for l in log if l['client']['name']=='slow'])==1)
    check('the posted form decodes to the typed draft',last['public'] and last['rules'][2]['claim']=='iss' and last['rules'][2]['kind']=='from_map' and len(last['rules'][2]['pairs'])==1 and last['rules'][1]['pairs'][0]['key']=='a',json.dumps(last))
    check('saving clears unsaved and shows a toast',pg.get_attribute('#client','data-unsaved')=='' and pg.locator('[data-toasts] output').count()==1, repr(pg.get_attribute('#client','data-unsaved')))
    check('the new row takes the server\'s id',pg.locator('.client_rule').nth(2).locator('input').first.get_attribute('name')=='rules[102].claim')
    # network loss, idempotency
    pg.fill('input[name=name]','offline'); ctx.set_offline(True); pg.click('main button[type=submit]'); pg.wait_for_timeout(200)
    check('a lost request says so and keeps the form',pg.locator('[data-toasts]').inner_text().count('did not go through')==1 and pg.input_value('input[name=name]')=='offline' and pg.get_attribute('#client','data-state') is None)
    keys=[]; pg.on('request',lambda r: keys.append(r.headers.get('idempotency-key')) if r.method=='POST' else None)
    pg.click('main button[type=submit]'); pg.wait_for_timeout(100); ctx.set_offline(False); pg.click('main button[type=submit]'); pg.wait_for_timeout(300)
    check('a retry of the same body carries the same key',len(keys)==2 and keys[0]==keys[1] and keys[0],str(keys))
    # an answer that a proxy or a crash put in place of the server's own
    saves=lambda: [l['key'] for l in json.loads(urllib.request.urlopen(f'{B}/log').read()) if 'client' in l and l['client']['name']=='once']
    pg.fill('input[name=name]','once')
    for status,of in ((502,None),(500,None),(503,'another')):
        before=len(saves()); pg.evaluate('''([status,of])=>{window.__here=1;const real=fetch;window.fetch=async(...asked)=>{window.fetch=real;await real(...asked);return new Response('',{status,headers:of?{'surface-build':of}:{}})}}''',[status,of])
        pg.click('main button[type=submit]'); pg.wait_for_timeout(400)
        check(f'a {status} in place of a saved answer is not sent again'+(' by another release' if of else ''),len(saves())==before+1 and pg.evaluate('window.__here')==1 and pg.input_value('input[name=name]')=='once',str(saves()))
    pg.click('main button[type=submit]'); pg.wait_for_timeout(300); check('and the next press carries the same key',len(set(saves()))==1 and saves()[0],str(saves()))
    # nav
    pg.evaluate('window.__doc=1'); pg.click('nav a[href="/ship"]'); pg.wait_for_selector('#ship'); pg.wait_for_timeout(100)
    check('a link swaps main without a load',pg.evaluate('window.__doc===1') and pg.url.endswith('/ship') and pg.title()=='Ship' and pg.locator('#ship').count()==1,str((pg.evaluate('window.__doc'),pg.url,pg.title(),pg.locator('#ship').count(),pg.locator('dialog[data-leave]').evaluate('d=>d.open'),pg.get_attribute('main form','data-unsaved'))))
    front(pg); f=pg.locator('[data-builds] li').first; f.locator('button').nth(1).focus(); pg.keyboard.press('Enter'); pg.wait_for_timeout(50)
    check('reordering by keyboard keeps focus on the button',pg.locator('[data-builds] li').nth(1).inner_text().startswith('identity') and (NAME=='webkit' or pg.evaluate('document.activeElement.ariaLabel')=='Move identity down'))
    pg.locator('[data-builds] li').nth(1).locator('button').first.click(); pg.wait_for_timeout(200)
    pg.go_back(); pg.wait_for_timeout(700)
    check('back returns to the last page, connected',pg.url.split('#')[0].endswith('/client') and pg.evaluate('window.__doc===1'),pg.url)
    n0=pg.locator('.client_rule').count(); pg.click('text=Add claim rule'); check('a swapped-in view is live',pg.locator('.client_rule').count()==n0+1)
    pg.click('button[type=reset]'); check('discard restores the saved state',pg.locator('.client_rule').count()==n0 and pg.get_attribute('#client','data-unsaved')=='')
    # without moveBefore, as in Safari
    pg.evaluate('delete Element.prototype.moveBefore'); pg.click('nav a[href="/ship"]'); pg.wait_for_timeout(250)
    pg.locator('[data-builds] li').first.locator('button').nth(1).focus(); pg.locator('[data-builds] li').nth(1).locator('button').first.focus(); pg.keyboard.press('Enter'); pg.wait_for_timeout(50)
    check('without moveBefore, reordering still keeps focus',(pg.evaluate('document.activeElement.ariaLabel') or '').startswith('Move') and pg.evaluate('document.activeElement.ariaLabel').endswith('up'))
    check('no page error in the forms',not [e for e in errs if not any(x in e for x in ('ERR_INTERNET','fetch','422','500','502','503','internal error','Load failed','NetworkError'))],str(errs[:4]))

def rollout(b,ctx,pg,errs):
    pg.goto(f'{B}/ship'); pg.wait_for_timeout(400); pg.locator('[data-builds] li').first.locator('button').nth(1).click()
    late=b.new_context().new_page(); late.route('**/ship/draft*',lambda r: (late.wait_for_timeout(500),r.continue_())); late.goto(f'{B}/ship'); late.wait_for_timeout(400); late.locator('[data-builds] li').first.locator('button').nth(1).click(no_wait_after=True)
    stopped(late,'nav a[href="/rollout"]'); asked=lambda: late.locator('dialog[data-leave]').count()==1 and late.locator('dialog[data-leave]').evaluate('d=>d.open'); soon=asked(); late.wait_for_timeout(700); check('a new order counts as unsaved before its answer arrives, and the question stays',soon and asked(),str((soon,late.url))); late.close()
    # rollout
    stopped(pg,'nav a[href="/rollout"]'); check('a new order counts as unsaved',pg.locator('dialog[data-leave]').evaluate('d=>d.open')); pg.click('button[value=leave]'); pg.wait_for_timeout(300)
    pg.locator('details').nth(1).locator('summary').click(); pg.locator('textarea').fill('Half a rea'); pg.locator('textarea').focus(); w=pg.locator('main p[role=status]').inner_text(); note=pg.locator('details p').nth(1).inner_text()
    pg.wait_for_timeout(2600)
    check('a refresh keeps the open details, the typed text and focus',pg.locator('details').nth(1).evaluate('d=>d.open') and pg.input_value('textarea')=='Half a rea' and pg.evaluate('document.activeElement.localName')=='textarea' and pg.locator('details p').nth(1).inner_text()!=note)
    copied=clipboard(ctx,pg)
    pg.click('text=Copy status'); pg.wait_for_timeout(100); check('an island runs the act its markup names',pg.locator('[data-part=said]').inner_text()=='Copied' and pg.evaluate(copied).startswith('Wave'))
    pg.locator('main [data-part=input]').fill('g'); pg.keyboard.press('Enter'); pg.wait_for_timeout(200); check('an island composes the listbox behaviour',pg.input_value('main [data-part=input]')=='gateway')
    pg.wait_for_timeout(1500); check('a refresh leaves what the behaviour added',pg.get_attribute('main [data-part=input]','role')=='combobox' and pg.input_value('main [data-part=input]')=='gateway'); pg.click('text=Copy status'); pg.wait_for_timeout(100); check('an island still works after patches replace its parts',pg.evaluate(copied)==pg.locator('[data-part=source]').inner_text())
    pg.wait_for_timeout(4000); pg.evaluate('()=>{const real=fetch;window.said=[];window.fetch=async(...a)=>{const r=await real(...a);said.push(r.status);return r}}'); pg.wait_for_timeout(1500); st=pg.evaluate('said')
    check('an unchanged page answers 304',st and set(st)=={304},str(st))
    check('no policy violation and no page error',not [e for e in errs if 'ERR_INTERNET' not in e and 'fetch' not in e and 'surface2' not in e and '422' not in e],str([e for e in errs if 'ERR_INTERNET' not in e and '422' not in e][:6]))

def policy(b,ctx,pg,errs):
    pg.goto(f'{B}/rollout'); pg.wait_for_timeout(300); unit='main [role=combobox]'; pg.focus(unit); pg.wait_for_timeout(200)
    pg.keyboard.press('ArrowDown'); pg.keyboard.press('ArrowDown'); act=pg.evaluate('document.getElementById(document.activeElement.getAttribute("aria-activedescendant")).textContent')
    pg.keyboard.press('Enter'); check('a combobox opens, moves and picks from the keyboard',act=='gateway' and pg.input_value(unit)=='gateway' and not pg.evaluate('document.querySelector("#units").matches(":popover-open")'),act)
    # early typing
    ctx2=b.new_context(); q=ctx2.new_page(); q.route('**/assets/live.*.js',lambda r:(time.sleep(.6),r.continue_())); q.goto(f'{B}/client',wait_until='commit'); q.wait_for_selector('.client_rule'); q.locator('.client_rule').first.locator('input').first.fill('sub'); q.wait_for_timeout(1300)
    check('what is typed before the module loads is kept and answered',q.locator('.client_rule').first.locator('[role=alert].field_error').count()==1 and q.locator('.client_rule').first.locator('input').first.input_value()=='sub')
    # no script
    ctx3=b.new_context(java_script_enabled=False); q=ctx3.new_page(); q.goto(f'{B}/client'); q.fill('input[name=name]','taken'); q.click('main button[data-kind=primary]')
    check('with no script the form posts and the refusal renders',q.locator('main .alert_root').inner_text().startswith('That name') and q.locator('.client_rule').count()>=2)
    csp=[e for e in errs if 'Content Security' in e or 'Trusted' in e]
    check('no policy violation and no page error',not [e for e in errs if 'ERR_INTERNET' not in e and 'fetch' not in e and 'surface2' not in e and '422' not in e],str([e for e in errs if 'ERR_INTERNET' not in e and '422' not in e][:6]))
    # styles and policy
    pg.goto(f'{B}/client'); pg.wait_for_timeout(300)
    check('the brand file overrides a token through its layer',pg.evaluate("getComputedStyle(document.documentElement).getPropertyValue('--accent')").strip()=='oklch(0.44 0.07 158)')
    check('a utility outranks the component it sits on',pg.evaluate("getComputedStyle(document.querySelector('.client_rule')).display")=='grid')
    r=pg.evaluate('''async()=>{const {served}=await import('@surface/core');const {apply}=await import('@surface/patch');
      const x=document.createElement('div');x.id='lanes';document.querySelector('main').append(x);apply('<template data-region="lanes"><div id="lanes"><ul><li id="l1">one</li><li id="l2">two</li><li id="l3">three</li></ul></div></template>');served.set(x,x.cloneNode(true));x.querySelector('#l1').textContent='mine';
      const say=(two)=>apply(`<template data-region="lanes"><div id="lanes"><ul><li id="l1" data-same></li><li id="l2">${two}</li><li id="l3" data-same></li></ul></div></template>`);
      say('two again');const once=[...x.querySelectorAll('li')].map(l=>l.textContent).join();say('and again');const twice=[...x.querySelectorAll('li')].map(l=>l.textContent).join();x.remove();return [once,twice]}''')
    check('rows an answer leaves out stay in what a script has changed',r==['mine,two again,three','mine,and again,three'],str(r))
    r=pg.evaluate('''async()=>{const seen=[];addEventListener('securitypolicyviolation',e=>seen.push(e.effectiveDirective));const w=()=>new Promise(r=>setTimeout(r,150));const o={};
      const T=(await import('@surface/patch'));const d=document.querySelector('main');
      T.apply('<template data-region="probe"></template>');
      const x=document.createElement('p');x.id='probe';d.append(x);
      T.apply('<template data-region="probe"><p id="probe"><b id="in" style="opacity:.5" onclick="window.h=1">p</b><svg width="100" height="10"><rect id="bar" width="40" height="10"/></svg></p></template>');
      const y=document.getElementById('in');o.styleAttr=getComputedStyle(y).opacity;y.click();o.handler=window.h??null;o.svg=document.getElementById('bar').getBBox().width;
      y.style.setProperty('opacity','.25');o.cssom=getComputedStyle(y).opacity;
      const add=(f)=>{const s=document.createElement('script');f(s);document.head.append(s)};
      try{add(s=>{s.src=(window.TT??=trustedTypes.createPolicy('surface2',{createScriptURL:v=>v})).createScriptURL('/loose.js')})}catch(e){o.secondPolicy=e.name}
      o.loose0=await import('/loose.js').then(()=>1,()=>'refused');
      const st=document.createElement('style');st.textContent='main{opacity:.1}';document.head.append(st);await w();o.styleTag=getComputedStyle(d).opacity;o.seen=[...new Set(seen)].sort();return o}''')
    print('policy',r)
    check('inline style, handler, style tag and a script outside /assets/ are refused',r['styleAttr']=='1' and r['handler'] is None and r['styleTag']=='1' and r['loose0']=='refused' and r['secondPolicy']=='TypeError')
    check('style set by a module and SVG geometry are allowed',r['cssom']=='0.25' and r['svg']==40)
    a,b2=[urllib.request.urlopen(f'{B}/client').read() for _ in range(2)]; check('two renders of one page are the same bytes',a==b2)

def shell(b,ctx,pg,errs):
    pg.goto(f'{B}/services'); pg.wait_for_timeout(300); wait=lambda n=350: pg.wait_for_timeout(n); active=lambda: pg.evaluate("document.activeElement.textContent.trim()||document.activeElement.ariaLabel")
    row=lambda n: pg.locator('tr',has_text=n)
    pg.evaluate("()=>{window.turns=0;const f=Document.prototype.startViewTransition;if(f)Document.prototype.startViewTransition=function(c){window.turns++;return f.call(this,c)}}")
    pg.click('text=gateway'); wait(); check('a row opens its panel in place, with a transition',pg.url.endswith('/services/gateway') and pg.locator('aside.panel_root h2').inner_text()=='gateway' and pg.evaluate("window.turns===+('startViewTransition' in Document.prototype)"),str((pg.url,pg.evaluate('window.turns'),pg.locator('aside.panel_root h2').all_inner_texts())))
    b0=row('gateway').locator('[aria-haspopup=menu]'); b0.focus(); pg.keyboard.press('Enter'); wait(); first=active(); pg.keyboard.press('ArrowDown'); second=active(); pg.keyboard.press('End'); last_=active(); pg.keyboard.press('m'); typed=active(); pg.keyboard.press('Escape'); wait()
    check('a menu opens on its first item, and arrows, End and letters move in it',[first,second,last_,typed]==['Open','Copy live version','Hold','Move to canary'],str([first,second,last_,typed]))
    check('closing a menu returns focus to its button',pg.evaluate("document.activeElement.ariaLabel")=='Actions for gateway' and b0.get_attribute('aria-expanded')=='false')
    row('orders').click(button='right',position={'x':300,'y':20}); wait(); box=pg.locator('#row-menu').bounding_box(); rb=row('orders').bounding_box()
    check('a right click opens the row menu at the pointer',abs(box['x']-rb['x']-300)<2 and abs(box['y']-rb['y']-20)<2,str(box))
    check('a quick right click asks for its own row',pg.get_attribute('#row-menu','aria-label')=='Actions for orders')
    x0=row('orders').locator('.track_next').bounding_box()['x']; row('orders').evaluate("tr=>{const seen=self.__mid=[],until=performance.now()+3000;const look=()=>{seen.push(Math.round(tr.querySelector('.track_next')?.getBoundingClientRect().x??0));performance.now()<until&&requestAnimationFrame(look)};look()}"); pg.click('#row-menu >> text=Move to canary')
    wait(700); mid=pg.evaluate('self.__mid'); x1=row('orders').locator('.track_next').bounding_box()['x']; check('promoting slides the build along its track',x1>x0+50 and any(x0+2<m<x1-2 for m in mid) and 'orders 26.52.3 is in canary' in pg.inner_text('[data-toasts]'),str((x0,sorted(set(mid)),x1)))
    pg.goto(f'{B}/services/identity'); pg.wait_for_timeout(300); pg.click('.panel_root button[command=show-modal]'); wait(); check('a dialog opens from markup alone',pg.locator('.panel_root dialog').evaluate('d=>d.open'))
    pg.locator('.panel_root dialog textarea').fill('Ready'); pg.click('.panel_root dialog button[type=submit]'); wait(500); check('a saved dialog closes and the page shows the result',not pg.locator('dialog[open]').count() and row('identity').locator('.track_root').get_attribute('data-stage')=='live' and row('identity').locator('.track_live').inner_text()=='26.52.1')
    pg.goto(f'{B}/services'); pg.wait_for_timeout(300); h0=pg.evaluate('history.length'); pg.locator('.services_query').press_sequentially('pay',delay=60); wait(400)
    check('filtering keeps focus and adds no history',pg.locator('tbody tr').count()==2 and pg.input_value('.services_query')=='pay' and pg.evaluate('document.activeElement.name')=='q' and pg.evaluate('history.length')==h0 and pg.url.endswith('q=pay'),str((pg.locator('tbody tr').count(),pg.input_value('.services_query'),active(),h0,pg.evaluate('history.length'))))
    pg.keyboard.press('Control+k'); wait(); pg.keyboard.type('find'); pg.keyboard.press('Enter'); wait(500); check('the palette goes to a page from the keyboard',pg.url.endswith('/findings') and not pg.locator('dialog[open]').count(),pg.url)
    pg.click('text=The base image'); wait(); pg.click('text=Mark as fixed'); wait(600); check('fixing a finding moves to the next one',pg.url.endswith('/wide-role') and pg.locator('.findings_item').count()==3 and pg.locator('nav a[href="/findings"] .side_count').inner_text()=='3',pg.url)
    pg.keyboard.press('Control+b'); wait(500); w=pg.locator('#sidebar').bounding_box()['width']; pg.reload(); check('a collapsed sidebar is collapsed in the first bytes',w<60 and pg.evaluate("document.documentElement.hasAttribute('data-rail')") and pg.locator('#sidebar').bounding_box()['width']<60); pg.wait_for_timeout(200); pg.keyboard.press('Control+b')

def shell_look(b,ctx,pg,errs):
    ctx3=b.new_context(java_script_enabled=False); wait=lambda n=350: pg.wait_for_timeout(n); active=lambda: pg.evaluate("document.activeElement.textContent.trim()||document.activeElement.ariaLabel"); row=lambda n: pg.locator('tr',has_text=n)
    pg.goto(f'{B}/parts'); pg.wait_for_timeout(300); pg.focus('#release-changes-tab'); pg.keyboard.press('ArrowRight'); wait(); u=pg.evaluate("(()=>{const t=document.querySelector('#release-checks-tab').getBoundingClientRect(),l=document.querySelector('[role=tablist]'),s=getComputedStyle(l,'::after');return [t.left-l.getBoundingClientRect().left,parseFloat(s.left)]})()")
    check('arrow keys move between tabs and the underline follows',active()=='Checks' and pg.locator('#release-checks').is_visible() and not pg.locator('#release-changes').is_visible() and abs(u[0]-u[1])<2,str(u))
    pg.goto(f'{B}/ship/live'); pg.wait_for_timeout(300); pg.evaluate("()=>{window.moving=0;const see=()=>{moving=Math.max(moving,[...document.querySelectorAll('[data-builds] li')].filter(l=>l.getAnimations().length).length);requestAnimationFrame(see)};see()}"); pg.locator('[data-builds] li').first.locator('button').nth(1).click(); pg.wait_for_timeout(400); check('a moved row animates from where it was',pg.evaluate('moving')==2,pg.evaluate('moving'))
    pg.locator('main button[type=reset]').click()
    cr=b.new_context(reduced_motion='reduce'); q=cr.new_page(); q.goto(f'{B}/ship/live'); q.wait_for_timeout(300); q.evaluate("()=>{window.turns=0;const f=Document.prototype.startViewTransition;if(f)Document.prototype.startViewTransition=function(c){window.turns++;return f.call(this,c)}}"); q.locator('[data-builds] li').first.locator('button').nth(1).click(); still=q.evaluate("document.getAnimations().length"); q.locator('main button[type=reset]').click(); q.click('nav a[href="/services"]'); q.wait_for_timeout(300)
    check('less motion means none',still==0 and q.evaluate('window.turns')==0 and q.evaluate("getComputedStyle(document.querySelector('.track_next')).transitionDuration").replace('0s','').strip(', ')=='',str((still,q.evaluate('window.turns'),q.evaluate("getComputedStyle(document.querySelector('.track_next')).transitionDuration"))))
    ctx3.new_page(); q=ctx3.pages[-1]; q.goto(f'{B}/services/gateway'); q.click('.panel_root button:has-text("Move to canary")'); check('with no script a build still moves',q.locator('tr',has_text='gateway').locator('.track_root').get_attribute('data-stage')=='canary' and q.url.endswith('/services/gateway'))
    pg.goto(f'{B}/services'); pg.click('button[aria-label="Lantern workspace"]'); wait(); pg.click('button[value=Cobalt]'); wait(500); check('a brand choice recolours every page',pg.evaluate("getComputedStyle(document.documentElement).getPropertyValue('--accent')").strip()=='oklch(0.47 0.15 262)'); 
    pg.click('button[aria-label="Lantern workspace"]'); wait(); pg.click('text=Reset the demo'); wait(500); check('resetting brings the first state back',row('identity').locator('.track_root').get_attribute('data-stage')=='canary')
    late=[e for e in errs if 'Content Security' in e or 'Uncaught' in e or 'Error' in e]; check('the shell raised no policy violation',len([e for e in late if '/services' in e or '/parts' in e])==0,str(late[-3:]))

def speed(b,ctx,pg,errs):
    m=client(); m['draft']['rules']=[dict(id=str(i),claim=f'c{i}',kind='from',value='',pairs=[],**{'from':'x'}) for i in range(1000)]
    h=render('client',m); import gzip; print('1000 rules html',len(h),'gz',len(gzip.compress(h.encode())))
    pg.goto(f'{B}/client'); pg.wait_for_timeout(200)
    t=pg.evaluate('''async s=>{const L=await import('@surface/core');const el=document.querySelector('[data-live]');let a=performance.now();L.views.get(el)(s);const make=performance.now()-a;const i=document.querySelectorAll('.client_rule input')[500];const r=[];for(let k=0;k<50;k++){i.value='v'+k;a=performance.now();i.dispatchEvent(new Event('input',{bubbles:true}));r.push(performance.now()-a)}r.sort((x,y)=>x-y);return {make,median:r[25],worst:r[49]}}''',h.split('<script type="application/json">')[1].split('</script>')[0])
    print('1000 rules, ms',t)

def parts(b,ctx,pg,errs):
    wait=lambda n=300: pg.wait_for_timeout(n); active=lambda: pg.evaluate("document.activeElement.textContent.trim()||document.activeElement.ariaLabel")
    pg.goto(f'{B}/services'); wait(); row=pg.locator('tr',has_text='orders'); button=row.locator('[aria-haspopup=menu]'); edge=lambda l: (lambda x: x['x']+x['width'])(l.bounding_box())
    row.click(button='right',position={'x':300,'y':20}); wait(); pg.keyboard.press('Escape'); wait(); button.click(); wait()
    check('a menu opens at its button after a right click elsewhere',abs(edge(pg.locator('#row-menu'))-edge(button))<12); pg.keyboard.press('Escape'); wait()
    button.focus(); pg.keyboard.press('ArrowUp'); wait(); check('the up arrow opens a menu on its last item',active()=='Hold',active()); pg.keyboard.press('Escape'); wait()
    pg.click('button[aria-label="Jarred, your account"]'); wait(); pg.keyboard.type('same as'); check('typing with a space finds a menu item',active()=='Same as this device',active()); pg.keyboard.press('Escape'); wait()
    pg.keyboard.press('Control+k'); wait(); pg.keyboard.type('zzz'); wait(100); check('the palette says when nothing matches','Nothing matches' in pg.inner_text('#palette'))
    pg.keyboard.press('Control+k'); wait(); check('the palette shortcut also closes it',not pg.locator('#palette').evaluate('d=>d.open')); pg.keyboard.press('Control+k'); wait(600); held=pg.evaluate("({typed:document.querySelector('#palette input').value,rows:document.querySelectorAll('#palette li:not([hidden])').length,open:document.querySelector('#palette').open})"); check('the palette opens empty again',held=={'typed':'','rows':14,'open':True},str(held)); pg.keyboard.press('Escape'); wait()
    freeze=lambda ms: pg.evaluate("ms=>document.getAnimations().forEach(a=>{a.pause();a.currentTime=ms})",ms); finish=lambda: pg.evaluate("document.getAnimations().forEach(a=>a.finish())")
    stray="""[...document.querySelectorAll('#sidebar nav a')].flatMap(a=>[...a.querySelectorAll('span')].filter(s=>{const c=getComputedStyle(s);return s.textContent.trim()&&c.display!='contents'&&+c.opacity>.05&&s.getBoundingClientRect().right>document.querySelector('#sidebar').getBoundingClientRect().right+1&&c.position=='fixed'})).length"""
    heights="[...document.querySelectorAll('#sidebar nav a')].map(a=>Math.round(a.getBoundingClientRect().height))"; seen=[]; tall=[]
    for _ in range(2):
        pg.click('side-toggle button'); wait(30)
        for ms in (20,60,120,200): freeze(ms); seen.append(pg.evaluate(stray)); tall+=pg.evaluate(heights)
        finish(); wait(100)
    check('collapsing the sidebar floats no label and wraps no link',sum(seen)==0 and set(tall)=={32},str((seen,set(tall))))
    pg.click('side-toggle button'); wait(500); pg.hover('nav a[href="/ship"]'); wait(500); shown=pg.evaluate("[...document.querySelectorAll('#sidebar .tip_content')].filter(t=>+getComputedStyle(t).opacity>.9).map(t=>[t.textContent,t.getBoundingClientRect().left>=document.querySelector('#sidebar').getBoundingClientRect().right-9])")
    check('a collapsed link shows its name beside it',shown==[['New ship',True]],str(shown)); names=pg.evaluate("[...document.querySelectorAll('#sidebar nav a')].map(a=>getComputedStyle(a.querySelector('.side_label')).visibility)"); check('a collapsed link keeps its accessible name',set(names)=={'visible'}); pg.mouse.move(800,600); pg.click('side-toggle button'); wait(500)
    pg.set_viewport_size({'width':1280,'height':330}); wait(100); foot=pg.locator('button[aria-label="Jarred, your account"]').bounding_box(); check('a short window scrolls the links and keeps the account button',foot['y']+foot['height']<=330,str(foot))
    pg.set_viewport_size({'width':390,'height':780}); wait(100); pad=pg.evaluate("(()=>{const a=document.querySelector('main a[data-kind=primary]'),r=document.createRange();r.selectNodeContents(a);const t=r.getBoundingClientRect(),b=a.getBoundingClientRect();return [t.left-b.left,b.right-t.right,innerWidth-b.right].map(Math.round)})()"); check('header buttons keep their padding on a phone',min(pad)>=6,str(pad))
    pg.click('.page_opener button'); wait(500); check('the drawer opens on a phone',pg.locator('#sidebar').bounding_box()['x']==0); pg.click('#sidebar a[href="/parts"]'); wait(600); check('following a link closes the drawer',pg.url.endswith('/parts') and not pg.locator('#sidebar').is_visible()); pg.set_viewport_size({'width':1280,'height':800})
    pg.goto(f'{B}/client'); wait(); pg.locator('.client_rule').first.locator('input').first.fill('iss'); wait(100); name=pg.evaluate("document.querySelector('.client_rule input').labels[0].textContent.trim()"); check('an error stays out of its field\'s name',name=='Claim name',name)

def lazy(b,ctx,pg,errs):
    def fresh(path,**k):
        c=b.new_context(viewport={'width':1280,'height':800},**k); q=c.new_page(); q.set_default_timeout(5000); got=[]; q.on('request',lambda r: r.url.endswith('.js') and got.append(r.url.split('/')[-1].split('.')[0])); q.goto(f'{B}/{path}'); q.wait_for_timeout(500); return c,q,got
    want={'services':{'core'},'services/identity':{'core'},'findings':{'core'},'parts':{'core'},'ship':{'core','patch','draft','unsaved'},'ship/live':{'core','live','ship-live','unsaved'},'client':{'core','live','client','unsaved'},'rollout':{'core','patch','refresh'}}
    loads={}
    for path in want: c,q,got=fresh(path); loads[path]=set(got); c.close()
    check('a page loads only the modules it uses before anyone touches it',loads==want,str({k:v for k,v in loads.items() if v!=want[k]}))
    c=b.new_context(**phone(viewport={'width':390,'height':800})); q=c.new_page(); q.set_default_timeout(5000); got=[]; q.on('request',lambda r: r.url.endswith('.js') and got.append(r.url.split('/')[-1].split('.')[0]))
    q.goto(f'{B}/parts'); q.wait_for_timeout(500); got.clear(); q.tap('#release-checks-tab'); q.wait_for_timeout(200)
    check('on a touch screen the first tap finds its module already there',q.locator('#release-checks').is_visible() and not got,str(got))
    q.goto(f'{B}/services'); check('the page title is whole on a phone',q.locator('h1').evaluate('h=>h.scrollWidth<=h.clientWidth'))
    q.goto(f'{B}/client'); q.wait_for_timeout(300); check('fields on a touch screen are large enough that Safari does not zoom',q.evaluate("[...document.querySelectorAll('input:not([type=hidden],[type=checkbox],[type=radio]),select,textarea')].every(e=>parseFloat(getComputedStyle(e).fontSize)>=16)")); c.close()

def early(b,ctx,pg,errs):
    def fresh(path,**k):
        c=b.new_context(viewport={'width':1280,'height':800},**k); q=c.new_page(); q.set_default_timeout(5000); got=[]; q.on('request',lambda r: r.url.endswith('.js') and got.append(r.url.split('/')[-1].split('.')[0])); q.goto(f'{B}/{path}'); q.wait_for_timeout(500); return c,q,got
    late=lambda q,name: q.route(f'**/assets/{name}.*.js',lambda r:(time.sleep(.4),r.continue_()))
    c,q,got=fresh('services'); late(q,'side-toggle'); q.click('side-toggle button'); q.wait_for_timeout(900); check('a click made before its module arrives still counts, once',q.evaluate("document.documentElement.hasAttribute('data-rail')")); c.close()
    c,q,got=fresh('parts'); late(q,'tab-set'); q.click('#release-checks-tab'); q.wait_for_timeout(900); check('a tab clicked early still opens',q.locator('#release-checks').is_visible() and not q.locator('#release-changes').is_visible()); c.close()
    c,q,got=fresh('parts'); late(q,'tab-set'); q.focus('#release-changes-tab'); q.keyboard.press('ArrowRight'); q.wait_for_timeout(900); check('an arrow key pressed before its module arrives still moves',q.locator('#release-checks').is_visible() and q.evaluate("document.activeElement.id")=='release-checks-tab'); c.close()
    c,q,got=fresh('services'); late(q,'pop-menu'); t=q.locator('tr',has_text='orders').locator('[aria-haspopup=menu]'); t.click(); q.wait_for_timeout(900); check('a menu opened before its module arrives gains its keys',q.locator('#row-menu').is_visible() and q.evaluate("document.activeElement.textContent.trim()")=='Open' and t.get_attribute('aria-expanded')=='true'); c.close()
    c,q,got=fresh('ship/live'); q.close(); q=c.new_page(); late(q,'ship-live'); q.goto(f'{B}/ship/live',wait_until='commit'); q.locator('[data-builds] li').nth(2).locator('button').first.click(); q.wait_for_timeout(1200); check('a live button pressed early still acts, once',[x.split()[0] for x in q.locator('[data-builds] li').all_inner_texts()]==['identity','customer','gateway'],str(q.locator('[data-builds] li').all_inner_texts())); c.close()
    c,q,got=fresh('client'); q.close(); q=c.new_page(); late(q,'unsaved'); q.goto(f'{B}/client',wait_until='commit'); q.fill('input[name=name]','Early'); q.wait_for_timeout(1000); check('a change made before the guard arrives counts as unsaved',q.get_attribute('#client','data-unsaved')=='yes'); c.close()

def drafts(b,ctx,pg,errs):
    names=lambda q=pg: [x.split()[0] for x in q.locator('[data-builds] li').all_inner_texts()]; wait=pg.wait_for_timeout
    pg.goto(f'{B}/ship'); wait(400); down=lambda q,n: q.locator(f'button[aria-label="Move {n} down"]')
    pg.evaluate("document.addEventListener('animationstart',()=>0);window.same=document.querySelector('[data-key=identity]')"); pg.fill('textarea','Half a reason')
    pg.route('**/ship/draft',lambda r:(time.sleep(.15),r.continue_())); down(pg,'identity').click(); down(pg,'identity').click(); wait(600)
    check('two quick presses both count, in order',names()==['gateway','customer','identity'],str(names()))
    check('a drawn answer keeps the row, the typed text and focus',pg.evaluate("same.isConnected") and pg.input_value('textarea')=='Half a reason' and (NAME=='webkit' or pg.evaluate('document.activeElement.ariaLabel')=='Move identity down'),str(pg.evaluate('document.activeElement.outerHTML'))[:200])
    pg.fill('textarea','Half'); pg.check('input[value=live_north]'); pg.fill('textarea','Half and more'); wait(500)
    check('what is typed while an answer is on its way stays',pg.input_value('textarea')=='Half and more' and pg.is_checked('input[value=live_north]') and pg.locator('main button[data-kind=primary]').inner_text()=='Ask for this release')
    check('a draft counts as unsaved',pg.get_attribute('#ship','data-unsaved')=='yes')
    pg.click('button[aria-label="Leave out gateway"]'); wait(400); check('a removed row goes and the count follows',names()==['customer','identity'] and '2 services' in pg.inner_text('aside.ship_summary'))
    pg.click('button[name=discard]'); wait(500); check('discard brings back what the server holds',names()==['identity','gateway','customer'] and pg.input_value('textarea')=='' and pg.is_checked('input[value=test]') and pg.get_attribute('#ship','data-unsaved')=='',str((names(),pg.input_value('textarea'),pg.get_attribute('#ship','data-unsaved'))))
    pg.unroute('**/ship/draft'); ctx.set_offline(True); down(pg,'identity').click(); wait(200); ctx.set_offline(False); check('a draft that fails says so and changes nothing',names()==['identity','gateway','customer'] and 'did not go through' in pg.inner_text('[data-toasts]'))
    pg.fill('textarea','x'); down(pg,'identity').click(); pg.click('main button[data-kind=primary]'); wait(500); check('saving waits for the draft before it',pg.url.endswith('/rollout'),pg.url)
    pg.goto(f'{B}/ship'); wait(300); pg.fill('textarea','x'); box=pg.locator('main button[data-kind=primary]').bounding_box(); pg.evaluate("new MutationObserver(()=>window.drawn=1).observe(document.querySelector('#ship'),{childList:true,subtree:true,characterData:true})"); pg.mouse.move(box['x']+9,box['y']+9); pg.evaluate('()=>{const f=fetch;window.fetch=async(...a)=>{const r=await f(...a);await new Promise(d=>setTimeout(d,1500));return r}}'); pg.check('input[value=live_north]'); pg.mouse.move(box['x']+9,box['y']+9); pg.mouse.down(); wait(1900); held=pg.evaluate('window.drawn'); pg.mouse.up(); wait(100); check('nothing moves while a button is held down',held is None and pg.evaluate('window.drawn')==1,str(held))
    c=b.new_context(java_script_enabled=False); q=c.new_page(); q.goto(f'{B}/ship'); q.fill('textarea','Kept'); down(q,'identity').click(); check('with no script a draft is a page',names(q)==['gateway','identity','customer'] and q.input_value('textarea')=='Kept',str(names(q))); c.close()
    check('no page error in the drafts',not [e for e in errs if not any(x in e for x in ('ERR_INTERNET','fetch','internal error','Load failed','NetworkError'))],str(errs[:4]))

def lost(b,ctx,pg,errs):
    def fresh(path,**k):
        c=b.new_context(viewport={'width':1280,'height':800},**k); q=c.new_page(); q.set_default_timeout(5000); got=[]; q.on('request',lambda r: r.url.endswith('.js') and got.append(r.url.split('/')[-1].split('.')[0])); q.goto(f'{B}/{path}'); q.wait_for_timeout(500); return c,q,got
    late=lambda q,name: q.route(f'**/assets/{name}.*.js',lambda r:(time.sleep(.4),r.continue_()))
    c,q,got=fresh('services'); late(q,'patch'); q.click('text=gateway'); q.wait_for_timeout(1200); check('a link followed before the patch module arrives still swaps in place',q.url.endswith('/gateway') and q.locator('aside.panel_root h2').inner_text()=='gateway'); c.close()
    c,q,got=fresh('client'); q.route('**/assets/patch.*.js',lambda r:r.abort()); q.fill('input[name=name]','taken'); q.click('main button[data-kind=primary]'); q.wait_for_timeout(700); check('a form posts by itself when the patch module cannot load',q.locator('main .alert_root').inner_text().startswith('That name')); c.close()
    c,q,got=fresh('rollout'); field='main [role=combobox]'; late(q,'pick-one'); q.focus(field); q.keyboard.type('g'); q.keyboard.press('Enter'); q.wait_for_timeout(900); check('typing and Enter before the combobox arrives still picks',q.input_value(field)=='gateway',q.input_value(field)); c.close()
    c,q,got=fresh('rollout')
    q.focus(field); q.wait_for_timeout(300)
    for h in ('/services','/rollout'): q.click(f'nav a[href="{h}"]'); q.wait_for_timeout(400)
    q.focus(field); q.keyboard.type('gat'); q.wait_for_timeout(1600); check('a combobox keeps its state through refreshes on a second visit',q.get_attribute(field,'aria-expanded')=='true' and q.locator('#units').is_visible(),str(q.get_attribute(field,'aria-expanded'))); q.keyboard.press('Enter'); check('and still picks',q.input_value(field)=='gateway'); c.close()
    c,q,got=fresh('services/identity'); q.locator('.panel_root button[command=show-modal]').click(); q.wait_for_timeout(300); q.fill('.panel_root dialog textarea','x'); c.set_offline(True); q.click('.panel_root dialog button[type=submit]'); q.wait_for_timeout(300); check('a first save with no connection says so, above the dialog',q.locator('[data-toasts]').inner_text().startswith('That did not go through') and q.locator('[data-toasts]').evaluate("t=>t.matches(':popover-open')")); c.set_offline(False); q.click('.panel_root dialog button[type=submit]'); q.wait_for_timeout(500); check('a lost request in a dialog can be sent again',q.locator('tr',has_text='identity').locator('.track_root').get_attribute('data-stage')=='live'); c.close()
    c,q,got=fresh('services/orders'); q.keyboard.press('Control+k'); q.wait_for_timeout(300); q.evaluate("import('@surface/patch').then(m=>m.toast('Over'))"); q.wait_for_timeout(300); check('a notice shows above an open dialog',q.evaluate("document.querySelector('[data-toasts]').matches(':popover-open')")); c.close()

def overlays(b,ctx,pg,errs):
    wait=lambda n=300: pg.wait_for_timeout(n); button=lambda n: pg.locator('tr',has_text=n).locator('[aria-haspopup=menu]'); shown=lambda s: pg.locator(s).evaluate("e=>e.matches(':popover-open,[open]')"); name=lambda: pg.evaluate('document.activeElement.ariaLabel')
    pg.goto(f'{B}/services'); wait(); pg.click('nav a[href="/findings"]'); wait(400); pg.keyboard.press('Control+k'); wait(); pg.go_back(); wait(500); check('going back closes what was open over the page',pg.url.endswith('/services') and not shown('#palette'))
    pg.goto(f'{B}/findings/wide-role'); wait(); pg.click('text=Mark as fixed'); wait(600); check('a notice is still there after a save that moves on','wide-role' not in pg.url and shown('[data-toasts]') and 'Off your list' in pg.inner_text('[data-toasts]'),pg.url)
    pg.goto(f'{B}/services'); wait(); button('orders').click(); wait(); pg.click('#row-menu >> text=Move to canary'); wait(500)
    dialog='#release-row'
    for n,by in (('identity','click'),('orders','keys')):
        if by=='click': button(n).click(); wait(); pg.click('#row-menu >> text=Release to live')
        else: button(n).focus(); pg.keyboard.press('ArrowDown'); wait(); pg.keyboard.type('rel'); pg.keyboard.press('Enter')
        wait(400); check(f'a menu item opens the one dialog, filled for {n}, by {by}',shown(dialog) and pg.inner_text(f'{dialog} h2').startswith(f'Release {n} ') and not shown('#row-menu'),pg.inner_text(f'{dialog} h2'))
        pg.keyboard.press('Escape'); wait(); check('closing it goes back to the row it came from',name()==f'Actions for {n}' and not shown(dialog),str(name()))
    button('orders').click(); wait(); pg.click('#row-menu >> text=Release to live'); wait(400); pg.fill(f'{dialog} textarea','Ready'); pg.click(f'{dialog} button[type=submit]'); wait(500); stage=lambda n: pg.locator('tr',has_text=n).locator('.track_root').get_attribute('data-stage'); check('and releases that row alone',(stage('orders'),stage('identity'))==('live','canary') and not shown(dialog),str((stage('orders'),stage('identity'))))
    pg.evaluate("document.querySelectorAll('tbody [aria-haspopup=menu]')[1].click()"); wait(400); check('a menu knows its opener when a press gives no focus, as in Safari',pg.evaluate("[...document.querySelectorAll('tbody [aria-haspopup=menu]')].map(b=>b.ariaExpanded).join()").split(',').index('true')==1); pg.keyboard.press('Escape'); wait()
    pg.evaluate("import('@surface/overlay').then(m=>{window.said=[];window.ask=()=>m.open(document.querySelector('#leave')).then(r=>said.push(r))})"); wait(100)
    for act in ("pg.click('#leave button[value=leave]')","pg.keyboard.press('Escape')","pg.click('#leave >> text=Stay')","pg.evaluate('ask()&&0')"): pg.evaluate('ask()&&0'); wait(150); eval(act,{'pg':pg}); wait(200)
    check('a script is told how each dialog ended, and an old answer never counts again',pg.evaluate('said')==[{'cancelled':False,'value':'leave'}]+[{'cancelled':True}]*3,str(pg.evaluate('said')))
    pg.goto(f'{B}/services'); wait(); pg.evaluate("document.querySelector('[data-toasts]').remove();import('@surface/patch').then(m=>m.toast('Kept','bad'))"); wait(); check('a page with no place for notices still shows a failure',shown('[data-toasts]') and pg.locator('[data-toasts]').is_visible())
    check('no page error from what opens over a page',not errs,str(errs[:4]))

def reader(b,ctx,pg,errs):
    got=[]; pg.on('request',lambda r: got.append(re.sub('[?&]_format=patch','',r.url.replace(B,''))) if '/assets/' not in r.url else None); wait=lambda n=300: pg.wait_for_timeout(n)
    pg.goto(f'{B}/services'); wait(); got.clear(); button=lambda n: pg.locator('tr',has_text=n).locator('[aria-haspopup=menu]')
    heights=lambda: pg.evaluate("[...document.querySelectorAll('tbody tr')].map(r=>r.offsetHeight)"); shut=heights(); hidden=[]
    for w in (1280,1100,1000,820,390):
        pg.set_viewport_size({'width':w,'height':800}); pg.goto(f'{B}/services'+('/identity' if w>1100 else '')); wait(150)
        if w==1280: check('opening a panel leaves every row the height it was',heights()==shut,str((shut,heights())))
        hidden+=pg.evaluate("w=>{const p=document.querySelector('aside.panel_root')?.getBoundingClientRect().left??innerWidth;return [...document.querySelectorAll('tbody [aria-haspopup=menu]')].filter(b=>b.getBoundingClientRect().right>p).map(()=>w)}",w)
    check('every row menu can be seen at every width, beside an open panel too',not hidden,str(hidden)); pg.set_viewport_size({'width':1280,'height':800}); pg.goto(f'{B}/services'); wait(); got.clear()
    check('a list of eight services holds one menu',pg.locator('main pop-menu').count()==1)
    button('orders').click(); wait(); check('a row menu is asked for once, by its own row',got==['/services/orders/menu'] and pg.get_attribute('#row-menu','aria-label')=='Actions for orders',str(got)); pg.keyboard.press('Escape'); wait(100)
    button('orders').click(); wait(); check('opening it again asks for nothing',got==['/services/orders/menu'],str(got)); pg.keyboard.press('Escape'); wait(100)
    pg.mouse.move(5,5); pg.evaluate("()=>{const f=window.fetch;window.fetch=(...a)=>new Promise(r=>setTimeout(()=>r(f(...a)),500))}"); button('payments').click(); wait(150); check('another row never shows the last row\'s actions','orders' not in (pg.get_attribute('#row-menu','aria-label') or '') and pg.locator('#row-menu [role=menuitem]').count()==0); wait(700)
    check('and takes focus once its own arrive',pg.evaluate("document.activeElement.textContent.trim()")=='Open' and pg.get_attribute('#row-menu','aria-label')=='Actions for payments'); pg.keyboard.press('Escape'); wait()
    button('orders').click(); wait(700); button('search').dispatch_event('pointerenter'); pg.mouse.move(*(lambda x:(x['x']+20,x['y']+20))(pg.locator('tr',has_text='search').bounding_box())); wait(700); check('pointing at another row leaves an open menu alone, with focus in it',pg.get_attribute('#row-menu','aria-label')=='Actions for orders' and pg.evaluate("document.activeElement.role")=='menuitem'); pg.keyboard.press('Escape'); wait()
    got.clear(); pg.hover('nav a[href="/findings"]'); wait(800); before=list(got); pg.click('nav a[href="/findings"]'); wait(400); check('resting on a link fetches its page, and the click uses it',before==['/findings'] and got==['/findings'] and pg.url.endswith('/findings'),str((before,got)))
    times={}
    for zone in ('Australia/Perth','Europe/London'):
        c=b.new_context(timezone_id=zone); q=c.new_page(); q.set_default_timeout(5000); q.goto(f'{B}/parts'); first=q.locator('time').first.inner_text(); q.wait_for_timeout(200); q.goto(f'{B}/parts'); times[zone]=(first,q.locator('time').first.inner_text(),q.locator('time').first.get_attribute('datetime'))
        if zone=='Europe/London': q.goto(f'{B}/ship'); q.wait_for_timeout(500); q.fill('textarea','x'); q.locator('[role=switch]').check(); said=q.locator('main').inner_text(); q.fill('input[type=datetime-local]','2027-03-28T01:30'); q.wait_for_timeout(150); q.click('main button[data-kind=primary]'); q.wait_for_timeout(400); skipped=q.locator('main .alert_root').inner_text(); q.fill('input[type=datetime-local]','2027-03-28T09:00'); q.wait_for_timeout(150); q.click('main button[data-kind=primary]'); q.wait_for_timeout(500); starts=q.inner_text('[data-toasts]')
        c.close()
    x,y=times.values(); check('a time is written in the reader\'s zone, and names the zone until it is known',x[1]!=y[1] and x[2][:14]==y[2][:14] and all('AE' in t[0] and 'AE' not in t[1] for t in (x,y)),str(times))
    check('a typed time is read in the reader\'s zone, and one that never happens is refused','London time' in said and 'never happens' in skipped and 'Starts 28 March 2027, 9:00 am' in starts,str((skipped,starts)))
    check('no page error for a reader',not [e for e in errs if '422' not in e],str(errs[:4]))

def shop(b,ctx,pg,errs):
    def ask(path,**h): r=urllib.request.urlopen(urllib.request.Request(f'{B}/{path}',headers={k.replace('_','-'):v for k,v in h.items()})); return r.headers,r.read().decode()
    h,html=ask('shop/tide-mug'); m,text=ask('shop/tide-mug',accept='text/markdown'); n,named=ask('shop/tide-mug?_format=md'); plain=urllib.request.build_opener(type('Stay',(urllib.request.HTTPRedirectHandler,),{'redirect_request':lambda *a: None}))
    def stay(path,**h):
        try: return plain.open(urllib.request.Request(f'{B}/{path}',headers={k.replace('_','-'):v for k,v in h.items()}))
        except urllib.error.HTTPError as e: return e
    sent=stay('shop/tide-mug',accept='text/markdown'); check('each format has its own address, and an agent that only sends a header is sent there',h['content-type'].startswith('text/html') and n['content-type'].startswith('text/markdown') and text==named and text.startswith('# Tide mug') and sent.headers['location']=='/shop/tide-mug?_format=md' and sent.headers['cache-control']=='no-store',str(sent.headers.items()))
    check('a shared page can be cached for everyone, in each format',all(x['cache-control'].startswith('public') and 'cookie' not in str(x.get_all('vary')) for x in (h,n)) and 'rel="alternate"' in html,str(h.items()))
    odd,_=ask('services',accept='text/vnd.surface-patch.html'); p,body=ask('services?q=a&_format=patch'); check('only the address decides what comes back, and no link repeats it',odd['surface-build'] is None and p['surface-build'] and body.startswith('<template') and '_format' not in body)
    away=stay('services?q=a&_format=patch',sec_fetch_dest='document'); check('opening a patch in a tab gives its page',away.headers['location']=='/services?q=a',str(away.headers.items()))
    zip_='br, gzip'; css=re.search(r'/assets/(app[^"]+css)',ask('services')[1])[1]; got={}
    for path,data in (('services',None),('services?_format=patch',None),('client?_format=patch',b'name=taken&rules[1].id=1'),('nothing-here',None),('shop/tide-mug?_format=md',None),('assets/'+css,None)):
        try: a=urllib.request.urlopen(urllib.request.Request(f'{B}/{path}',data,{'accept-encoding':zip_,'sec-fetch-site':'same-origin'}))
        except urllib.error.HTTPError as e: a=e
        got[path]=(a.status,a.headers['content-encoding'],len(a.read()))
    check('every answer is compressed here, a refusal included',got['client?_format=patch'][0]==422 and all(e=='br' or n<256 for _,e,n in got.values()),str(got))
    check('the same words whoever asks',ask('shop/tide-mug',cookie='zone=Europe/London')[1]==html)
    pg.goto(f'{B}/shop/tide-mug'); pg.wait_for_timeout(300); check('a theme has its own look and the kit still works',pg.evaluate("getComputedStyle(document.body).fontFamily").startswith('Georgia') and pg.is_checked('input[value="250 ml"]')); pg.click('text=350 ml'); check('a size can be picked',pg.is_checked('input[value="350 ml"]'))
    pg.click('nav >> text=Low bowl'); pg.wait_for_timeout(500); check('a sold out product has nothing to add to a bag',pg.url.endswith('/low-bowl') and pg.locator('form').count()==0 and 'Sold out' in pg.inner_text('main'))
    page,shop=ask('services')[1],ask('shop/tide-mug')[1]; listed=lambda t: json.loads(re.search(r'type="importmap">(.*?)</script>',t)[1])['imports']; faces=lambda t: re.findall(r'rel="preload" href="/assets/([a-z-]+)[^"]*woff2"',t)
    check('a page names its own islands and no others',all(k.startswith('@surface/') for k in listed(page)) and 'pop-menu' in page and 'sign-here' not in page and 'data-island="/assets/' in page,str(listed(page)))
    check('a page for the public loads less',listed(shop)['@surface/core'].startswith('/assets/core.shop.') and shop.count('core.shop.')==2 and 'data-kind="shop"' in shop and not faces(shop) and faces(page)==['allo'],str((listed(shop)['@surface/core'],faces(page),faces(shop))))
    got=[]; pg.on('request',lambda r: got.append(r.url) if '.woff2' in r.url else None); pg.goto(f'{B}/services'); pg.wait_for_timeout(400); first=len(got); pg.evaluate("document.querySelector('h1').textContent='Łódź'"); pg.wait_for_timeout(500)
    check('letters outside English come only when a page shows one',first==1 and len(got)==2 and 'allo-more' in got[1],str(got))
    pg.evaluate("window.__doc=1"); pg.click('text=gateway'); pg.wait_for_timeout(500); same=pg.evaluate('window.__doc'); pg.evaluate("document.documentElement.dataset.kind='shop'"); pg.click('nav >> text=Findings'); pg.wait_for_timeout(700)
    check('a link to another kind of page loads it in full',same==1 and pg.evaluate('window.__doc') is None and pg.url.endswith('/findings'),str((same,pg.url)))
    check('no page error in the shop',not errs,str(errs[:4]))

SECTIONS={'parity-client':lambda *a: parity(*a,'client'),'parity-ship':lambda *a: parity(*a,'ship-live'),'forms':forms,'drafts':drafts,'rollout':rollout,'overlays':overlays,'reader':reader,'shop':shop,'policy':policy,'shell':shell,'shell-look':shell_look,'parts':parts,'lazy':lazy,'early':early,'lost':lost,'speed':speed}

def one(name):
    with sync_playwright() as p:
        b=launch(p); ctx=b.new_context(viewport={'width':1280,'height':800}); pg=ctx.new_page(); pg.set_default_timeout(5000)
        errs=[]; pg.on('console',lambda m: errs.append(m.text) if m.type=='error' else None); pg.on('pageerror',lambda e: errs.append(str(e)))
        t=time.time(); SECTIONS[name](b,ctx,pg,errs); print(f'{time.time()-t:.0f} s'); b.close()
    sys.exit(bool(bad))

def start(name,port):
    env={**os.environ,'PORT':str(port),'SURFACE_TEST':'1'}
    server=subprocess.Popen([ROOT/'target/debug/workbench','serve'],cwd=ROOT,env=env,stdout=subprocess.PIPE,text=True)
    if not server.stdout.readline(): sys.exit(f'port {port} is not free')
    return server,subprocess.Popen([sys.executable,__file__,name],env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True)

def run(names,port):
    def each(i):
        server,job=start(names[i],port+i)
        try: out,_=job.communicate(timeout=180)
        except subprocess.TimeoutExpired: job.kill(); out=job.communicate()[0]+'stuck for three minutes'
        server.terminate(); return f'{names[i]}\n'+''.join(f'  {l}\n' for l in out.splitlines()),job.returncode
    failed=[]
    with ThreadPoolExecutor(MANY) as pool:
        for name,(said,code) in zip(names,pool.map(each,range(len(names)))):
            print(said,end='',flush=True)
            if code: failed.append(name)
    return failed

if __name__=='__main__':
    if len(sys.argv)==2 and 'PORT' in os.environ: one(sys.argv[1])
    subprocess.run(['cargo','run','-q','-p','workbench','--','build'],cwd=ROOT,check=True,stdout=subprocess.DEVNULL)
    names=sys.argv[1:] or [n for n in SECTIONS if n!='speed']
    failed=run(names,4410+PORTS)
    if not sys.argv[1:]: failed+=run(['speed'],4410+PORTS)
    print('failed: '+', '.join(failed) if failed else 'every section passes'); sys.exit(bool(failed))
