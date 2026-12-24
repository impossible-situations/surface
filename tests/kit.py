"""The kit's behaviours: keys, focus and what a screen reader is told. `python3 tests/kit.py` runs every section side by side, `python3 tests/kit.py menus` one of them."""
import os,re,subprocess,sys,tempfile,time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from playwright.sync_api import sync_playwright
from engine import MANY,NAME,PORTS,faults,front,launch,phone,result
ROOT=Path(__file__).resolve().parent.parent; PORT=4788+PORTS; B=f'http://127.0.0.1:{PORT}'
bad=[]
def check(n,c,d=''): said,failed=result(n,c,d); print(said,flush=True); failed and bad.append(n)

SPOKEN="""()=>{window.said=[];window.sent=[];const send=window.fetch;window.fetch=(to,how)=>{how?.method?.toUpperCase()==='POST'&&sent.push(String(how.body));return send(to,how)};const real=document.ariaNotify;if(real)document.ariaNotify=function(w){said.push(w);return real.apply(this,arguments)};
new MutationObserver(all=>all.forEach(m=>{const el=m.target.closest?.('[data-say]')??m.target.parentElement?.closest('[data-say]');if(el&&el.textContent)said.push(el.textContent)})).observe(document,{subtree:true,childList:true,characterData:true})}"""

class Desk:
    def __init__(s,b,**how):
        s.b=b; s.ctx=b.new_context(**{'viewport':{'width':1280,'height':900},**how}); s.pg=s.ctx.new_page(); s.pg.set_default_timeout(5000); s.errs=[]
        s.pg.on('pageerror',lambda e:s.errs.append(str(e)))
        s.open()
    def open(s): s.pg.goto(f'{B}/parts'); s.pg.wait_for_load_state('load'); front(s.pg); s.pg.evaluate(SPOKEN)
    def at(s,sel): return s.pg.locator(sel).first
    def focus(s,sel): s.at(sel).scroll_into_view_if_needed(); s.at(sel).focus()
    def key(s,*keys):
        for k in keys: s.pg.keyboard.press(k)
        s.wait(30)
    def wait(s,ms): s.pg.wait_for_timeout(ms)
    def js(s,code,arg=None): return s.pg.evaluate(code,arg)
    def on(s): return s.js("()=>{const e=document.activeElement;return (e.ariaLabel||e.textContent||'').trim()}")
    def attr(s,sel,name): return s.at(sel).get_attribute(name)
    def value(s,sel): return s.at(sel).input_value()
    @property
    def posts(s): return s.js('sent')
    def said(s): s.wait(200); return s.js('said')
    def until(s,code,ms=3000):
        for _ in range(ms//50):
            if s.js(code): return True
            s.wait(50)
        return False
    def middle(s,sel): b=s.at(sel).bounding_box(); return b['x']+b['width']/2,b['y']+b['height']/2
    def drag(s,sel,dx,dy,steps=8,let_go=True):
        x,y=s.middle(sel); s.pg.mouse.move(x,y); s.pg.mouse.down(); s.pg.mouse.move(x+dx,y+dy,steps=steps); let_go and s.pg.mouse.up()
    def done(s,name): check(f'{name}: no script failed',not faults(s.errs),s.errs[:3]); s.ctx.close()

OPEN="(id)=>document.getElementById(id).matches(':popover-open')"
def fields(b):
    d=Desk(b); sel='select[name=demo-region]'
    d.focus(sel); d.at(sel).select_option('Melbourne'); check('a select is the browser\'s own, and its label names it',d.value(sel)=='Melbourne' and d.js("document.querySelector('select[name=demo-region]').labels[0].textContent")=='Region')
    n='input[name=demo-copies]'; d.focus(n); d.key('ArrowUp'); check('an arrow steps a number',d.value(n)=='4',d.value(n))
    d.key('PageUp'); check('Page Up steps it by ten',d.value(n)=='14',d.value(n)); d.key('PageDown','PageDown','PageDown'); check('it stops at its lowest',d.value(n)=='0' or d.value(n)=='4',d.value(n))
    was=int(d.value(n)); d.at('step-by [data-part=more]').click(); check('a button steps it once',int(d.value(n))==was+1,d.value(n))
    x,y=d.middle('step-by [data-part=more]'); d.pg.mouse.move(x,y); d.pg.mouse.down(); d.wait(900); d.pg.mouse.up(); held=int(d.value(n)); check('holding a button keeps stepping',held>was+4,held)
    d.wait(300); check('and it stops when it is let go',int(d.value(n))==held,(held,d.value(n)))
    def types(sel,words): d.at(sel).fill(''); d.focus(sel); d.pg.keyboard.type(words); d.at(sel).blur(); return d.value(sel),d.js("s=>document.querySelector(s).validationMessage",sel)
    h='input[name=demo-hours]'; whole=[('12','12'),('007','7'),('1,5','1.5'),('0,125','0.125'),('1,000','1000'),('1.000','1000'),('1 000','1000'),('1,00,000','100000'),('٤٢','42'),('４２','42'),('−3','-3')]; got=[(w,types(n,w)[0]) for w,_ in whole]; check('a whole number is read however it is written',got==whole,got)
    parted=[('7,25','7.25'),('7.25','7.25'),('.5','0.5'),('1.50','1.50'),('1,234.5','1234.5'),('1.234,5','1234.5')]; got=[(w,types(h,w)[0]) for w,_ in parted]; check('and so is one with a part',got==parted,got)
    odd=['abc','1e1','--5','1 2','12kg','$5']; got=[(w,types(n,w)) for w in odd]; check('what is not a number is kept as typed, and refused',all(v==w and 'number' in m for w,(v,m) in got),got)
    got=[types(h,w) for w in ('1,000','1.000')]; check('what could be two numbers is not guessed',[v for v,_ in got]==['1,000','1.000'] and all(m for _,m in got),got)
    got=[types(n,w) for w in ('99','-3','1.5')]; check('a number outside the limits is kept, and the browser says why',[v for v,_ in got]==['99','-3','1.5'] and all(m for _,m in got) and types(n,'50')==('50','') and types(n,'')==('',''),got)
    types(n,'abc'); d.focus(n); d.key('ArrowUp'); check('stepping leaves what is not a number alone',d.value(n)=='abc',d.value(n)); d.at(n).fill('99'); d.key('ArrowUp'); up=d.value(n); d.key('ArrowDown'); check('stepping from outside the limits only goes back in',(up,d.value(n))==('99','50'),(up,d.value(n)))
    d.at(h).fill('0.1'); d.key('Tab'); d.focus(h); d.key('ArrowUp'); a=d.value(h); d.key('ArrowUp','ArrowUp','ArrowDown'); check('a step goes to the next one allowed',(a,d.value(h))==('0.25','0.50'),(a,d.value(h)))
    d.at(n).fill(''); d.focus(n); d.key('ArrowUp'); check('stepping an empty number starts at its lowest',d.value(n)=='0',d.value(n)); d.wait(150); check('a step is spoken','0' in d.js('said'),d.js('said'))
    d.at(n).fill('5'); x,y=d.middle(n); d.pg.mouse.move(x,y); d.pg.mouse.wheel(0,-240); d.wait(150); check('the wheel leaves a number alone',d.value(n)=='5',d.value(n))
    d.js("s=>{const at=document.querySelector(s).closest('step-by'),form=document.createElement('form');at.before(form);form.append(at)}",n); d.at(n).fill('99'); was=d.js("s=>document.querySelector(s).form.checkValidity()",n); d.js("s=>document.querySelector(s).form.reset()",n); d.wait(50); check('a form that is reset can be sent again',not was and d.js("s=>document.querySelector(s).form.checkValidity()",n),d.value(n))
    check('the step buttons have names and are not Tab stops',d.js("[...document.querySelectorAll('step-by button')].every(x=>x.ariaLabel&&x.tabIndex===-1)"))
    p='input[name=demo-password]'; d.at(p).fill('secret'); d.at('show-word button').click()
    check('a password is shown, and its button says so',(d.attr(p,'type'),d.attr('show-word button','aria-pressed'))==('text','true')); check('the button keeps one name',d.attr('show-word button','aria-label')=='Show password')
    d.focus('show-word button'); d.key(' '); d.wait(50); check('a key hides it again',d.attr(p,'type')=='password',d.attr(p,'type'))
    c='input[name=demo-code]'; d.focus(c); d.pg.keyboard.type('12a3'); d.wait(150); check('a code takes digits and nothing else',d.value(c)=='123',d.value(c))
    d.js("""()=>{const i=document.querySelector('input[name=demo-code]'),t=new DataTransfer();t.setData('text','987 654');const e=new ClipboardEvent('paste',{bubbles:true,cancelable:true});Object.defineProperty(e,'clipboardData',{value:t});i.dispatchEvent(e)}""")
    check('a pasted code loses its gap',d.value(c)=='987654',d.value(c)); check('a phone can offer the code',(d.attr(c,'autocomplete'),d.attr(c,'inputmode'))==('one-time-code','numeric'))
    check('every new field is named by its label',d.js("['demo-copies','demo-password','demo-code'].every(n=>document.querySelector(`[name=${n}]`).labels.length===1)"))
    d.done('fields')

def pickers(b):
    d=Desk(b); i='pick-from input[role=combobox]'; L="document.querySelector('pick-from [role=listbox]')"
    d.focus(i); d.key('ArrowDown'); check('the first key opens a picker',d.until(f"{L}.matches(':popover-open')")); check('it says it is open',d.attr(i,'aria-expanded')=='true')
    here="(()=>{const i=document.querySelector('pick-from input[role=combobox]');return document.getElementById(i.getAttribute('aria-activedescendant'))?.dataset.value})()"
    check('it starts at what is chosen',d.js(here)=='ana',d.js(here)); d.key('ArrowDown'); check('an arrow moves to the next, and focus stays in the field',d.js(here)=='ben' and d.js("document.activeElement.role")=='combobox')
    d.key('ArrowDown','ArrowDown'); check('one that is not offered is passed over',d.js(here)=='ana',d.js(here))
    d.key('ArrowDown','Enter'); check('Enter chooses, closes and fills in both',(d.value(i),d.value('input[name=owner]'),d.attr(i,'aria-expanded'))==('Ben Okafor','ben','false'))
    d.key('ArrowDown'); check('the chosen one is marked',d.js(f"{L}.querySelector('[aria-selected=true]').dataset.value")=='ben')
    d.key('Escape'); check('Escape closes it and changes nothing',d.attr(i,'aria-expanded')=='false' and d.value(i)=='Ben Okafor')
    d.js("document.querySelector('pick-from input[role=combobox]').select()"); d.pg.keyboard.type('zz'); d.wait(100); check('an empty list says so',d.js(f"{L}.matches(':popover-open')") and d.at('pick-from .picker_none').is_visible()); check('and it is spoken','Nothing matches' in d.said(),d.said())
    d.key('Tab'); d.wait(50); check('leaving puts back what was chosen, and closes',d.value(i)=='Ben Okafor' and d.attr(i,'aria-expanded')=='false',d.value(i))
    m='#pickers pick-from[data-many=true] input[role=combobox]'; d.focus(m); d.pg.keyboard.type('n'); L2="document.getElementById('readers-list')"
    check('a list is asked for as someone types',d.until(f"{L2}.matches(':popover-open')&&{L2}.querySelectorAll('[data-value]').length===5"),d.js(f"{L2}.querySelectorAll('[data-value]').length"))
    check('what is chosen already is marked',d.js(f"{L2}.querySelector('[aria-selected=true]')?.dataset.value")=='ana')
    d.key('ArrowDown','Enter'); d.wait(30); vals="[...document.querySelectorAll('input[name=readers]')].map(x=>x.value).join()"; check('Enter adds one, empties the field and stays open',d.js(vals)=='ana,ben' and d.value(m)=='' and d.js(f"{L2}.matches(':popover-open')"),d.js(vals))
    check('several can be chosen, and the list says so',d.attr('#readers-list','aria-multiselectable')=='true')
    d.key('Backspace'); check('Backspace in the empty field takes the last off',d.js(vals)=='ana',d.js(vals)); check('and it is spoken','Ben Okafor removed' in d.said(),d.said())
    d.key('ArrowLeft'); check('the left arrow goes to what is chosen',d.on()=='Remove Ana Ruiz',d.on()); d.key('Delete'); d.wait(30); check('Delete takes it off, and focus comes back',d.js(vals)=='' and d.js('document.activeElement.role')=='combobox',d.js(vals))
    slow=[]
    def answer(r):
        if 'q=chl' in r.request.url and 'q=chlo' not in r.request.url: slow.append(r); return
        r.continue_()
    d.pg.route('**/parts/people?*',answer); d.focus(m); d.pg.keyboard.type('chl'); d.wait(300); d.pg.keyboard.type('o'); d.wait(500)
    for r in slow:
        try: r.fulfill(body='<template data-region="readers-list"><ul id="readers-list" role="listbox"><li role="option" data-value="late">late</li></ul></template>',content_type='text/html')
        except Exception: pass
    d.wait(200); check('an older answer is never shown',bool(slow) and d.js(f"[...{L2}.querySelectorAll('[data-value]')].map(x=>x.dataset.value).join()")=='chloe',d.js(f"{L2}.textContent"))
    d.key('Escape'); d.js("document.querySelector('#pickers pick-from[data-many=true] input[role=combobox]').value=''")
    t='tag-in input[data-part=input]'; tags="[...document.querySelectorAll('tag-in li input')].map(x=>x.value).join()"
    d.focus(t); d.pg.keyboard.type('new'); d.key('Enter'); check('Enter adds a tag and does not send the form',d.js(tags)=='stores,urgent,new' and not d.posts,(d.js(tags),d.posts)); d.pg.keyboard.type('two,'); d.wait(30); check('a comma adds one',d.js(tags)=='stores,urgent,new,two',d.js(tags))
    d.pg.keyboard.type('new'); d.key('Enter'); check('the same tag is not added twice',d.js(tags)=='stores,urgent,new,two',d.js(tags))
    d.at('tag-in li button').click(); check('a tag is taken off by its button',d.js(tags)=='urgent,new,two' and d.on().startswith('Remove urgent'),(d.js(tags),d.on()))
    d.focus(t); d.pg.keyboard.type('last'); d.at('#pickers button[type=submit]').click(); d.until("document.querySelector('[data-toasts] output')"); sent=d.posts[-1] if d.posts else ''
    check('the form sends every value, with the word not yet entered',all(x in sent for x in ('owner=ben','tags=urgent','tags=last')) or all(x in sent for x in ('"owner"\r\n\r\nben','urgent','last')),sent[:400]); check('and no blank one',not re.search(r'tags=(&|$)',sent),sent[:400])
    d.done('pickers')

def menus(b):
    d=Desk(b); opener='[aria-haspopup=menu]:has-text("Options")'; menu=d.attr(opener,'popovertarget')
    d.focus(opener); d.key('ArrowDown'); check('the down arrow opens a menu at its first item',d.until(f"document.getElementById('{menu}').matches(':popover-open')") and d.until("document.activeElement.role==='menuitem'") and d.on()=='Copy version',d.on())
    d.key('ArrowDown','ArrowDown'); check('an item that is not offered is passed over',d.on().startswith('Move to'),d.on())
    d.key('ArrowRight'); d.wait(100); check('the right arrow goes into a nested menu',d.on()=='Test',d.on()); check('its item says it is open',d.attr('[aria-haspopup=menu]:has-text("Move to")','aria-expanded')=='true')
    d.key('End','ArrowRight'); d.wait(100); check('and into one inside that',d.on()=='One store',d.on()); d.key('ArrowLeft'); check('the left arrow comes back out to its item',d.on()=='Live',d.on())
    d.key('Escape'); d.wait(50); check('Escape closes one menu at a time',d.js(OPEN,menu) and d.on().startswith('Move to'),d.on())
    d.pg.keyboard.type('del'); check('typing goes to the item that starts so',d.on()=='Delete build',d.on()); d.key('Home'); check('Home goes to the first',d.on()=='Copy version',d.on())
    roles=d.js(f"[...document.getElementById('{menu}').children].flatMap(x=>[x,...x.querySelectorAll('[aria-checked]')]).filter(x=>x.ariaChecked).map(x=>x.role+x.ariaChecked).join()"); check('items that are on say so',roles=='menuitemcheckboxtrue,menuitemradiotrue,menuitemradiofalse',roles)
    d.key('Tab'); d.wait(50); check('Tab closes the menu',not d.js(OPEN,menu))
    d.at(opener).click(); d.wait(100); d.at('[role=menuitem]:has-text("Move to")').hover(); sub=d.attr('[aria-haspopup=menu]:has-text("Move to")','popovertarget')
    check('pointing at an item opens its menu',d.until(f"document.getElementById('{sub}').matches(':popover-open')")); a=d.at('[role=menuitem]:has-text("Move to")').bounding_box(); c=d.at(f'#{sub}').bounding_box(); check('beside it',c['x']>=a['x']+a['width']-12 or c['x']+c['width']<=a['x']+12,(a,c))
    x=a['x']+a['width']*.7; y=a['y']+a['height']/2; d.pg.mouse.move(x,y); right=c['x']>a['x']; end=c['x']+(20 if right else c['width']-20)
    for k in range(1,9): d.pg.mouse.move(x+(end-x)*k/8,y+(c['y']+c['height']-12-y)*k/8); d.wait(12)
    d.wait(200); check('the pointer can cross other items on its way there',d.js(OPEN,sub)); d.at(f'#{menu} [role=menuitem]:has-text("Copy version")').hover(); d.wait(300); check('and it closes when the pointer goes elsewhere',not d.js(OPEN,sub) and d.js(OPEN,menu))
    d.at(f'#{menu} [role=menuitem]:has-text("Copy version")').click(); d.wait(100); check('choosing closes the menu, and focus goes back',not d.js(OPEN,menu) and d.on()=='Options',d.on())
    area=d.at('[data-area]'); area.scroll_into_view_if_needed(); bx=area.bounding_box(); act=d.attr('[aria-label="Build actions"]','popovertarget'); area.click(button='right',position={'x':80,'y':30}); d.wait(200)
    m=d.at(f'#{act}').bounding_box(); check('a right click opens the menu where the pointer is, and it stays',d.js(OPEN,act) and abs(m['x']-bx['x']-80)<12 and abs(m['y']-bx['y']-30)<12,(m,bx)); check('its first item has focus',d.on()=='Release',d.on())
    d.key('Escape'); d.wait(50); check('Escape closes it',not d.js(OPEN,act)); area.click(button='right',position={'x':80,'y':30}); d.wait(150); d.pg.mouse.click(5,5); d.wait(100); check('so does a press elsewhere',not d.js(OPEN,act))
    d.done('menus')
    if NAME=='firefox': return
    t=Desk(b,**phone(viewport={'width':390,'height':800})); t.wait(400); a=t.at('[data-area]'); a.scroll_into_view_if_needed(); act=t.attr('[aria-label="Build actions"]','popovertarget'); x,y=t.middle('[data-area]')
    t.js("""([x,y])=>{const el=document.elementFromPoint(x,y);el.dispatchEvent(new PointerEvent('pointerdown',{bubbles:true,pointerType:'touch',isPrimary:true,clientX:x,clientY:y}))}""",[x,y]); t.wait(700); check('holding a finger down opens it too',t.js(OPEN,act)); t.done('menus on a phone')

def choices(b):
    d=Desk(b); d.focus('[role=tab]'); d.key('ArrowRight'); check('the first key moves between tabs',d.until("document.activeElement.textContent.trim()==='Checks'") and d.at('text=All 12 checks passed').is_visible(),d.on())
    d.key('End','ArrowRight'); check('End goes to the last, and an arrow wraps',d.on()=='Changes',d.on()); check('one tab is a Tab stop',d.js("[...document.querySelectorAll('[role=tab]')].filter(x=>x.tabIndex===0).length")==1)
    a='tick-all input'; d.at(a).scroll_into_view_if_needed(); box="[...document.querySelectorAll('input[name=stores]')].map(x=>+x.checked).join('')"; d.until("document.querySelector('tick-all input').indeterminate"); check('a box for all of them is mixed when they differ',d.js("document.querySelector('tick-all input').indeterminate"))
    d.focus(a); d.key(' '); check('ticking it ticks them all',d.js(box)=='111',d.js(box)); d.key(' '); check('and again clears them',d.js(box)=='000',d.js(box)); d.at('input[name=stores][value=syd]').click(); d.at('input[name=stores][value=per]').click(modifiers=['Shift']); check('Shift and a click ticks a run',d.js(box)=='111' and d.js("document.querySelector('tick-all input').checked"),d.js(box))
    s='input[name=share]'; d.focus(s); d.key('ArrowRight'); check('an arrow moves a slider, and its words follow',d.value(s)=='21' and d.at('slide-ends output').inner_text()=='21%' and d.attr(s,'aria-valuetext')=='21%',(d.value(s),d.at('slide-ends output').inner_text()))
    lo,hi='input[name=low]','input[name=high]'; d.focus(lo); d.key('End'); check('one end stops at the other',d.value(lo)=='320' and d.value(hi)=='320',(d.value(lo),d.value(hi))); d.key('Home'); check('and goes back',d.value(lo)=='0')
    r=d.at(hi).bounding_box(); d.pg.mouse.click(r['x']+r['width']*.8,r['y']+r['height']/2); d.wait(50); check('a press on the line moves the nearer end',390<=int(d.value(hi))<=420 and d.value(lo)=='0',(d.value(lo),d.value(hi)))
    r=d.at(hi).bounding_box(); x=r['x']+10+(r['width']-20)*int(d.value(hi))/500; y=r['y']+r['height']/2; d.pg.mouse.move(x,y); d.pg.mouse.down(); d.pg.mouse.move(x-120,y,steps=6); d.pg.mouse.up(); d.wait(50); check('an end is dragged',200<int(d.value(hi))<330,d.value(hi)); check('both ends have names of their own',(d.attr(lo,'aria-label'),d.attr(hi,'aria-label'))==('Lowest price','Highest price'))
    t='[role=toolbar] '; d.focus(t+'button'); d.key('ArrowRight'); check('arrows move along a toolbar',d.on()=='Roll back',d.on()); d.key('ArrowRight'); check('into its groups',d.on()=='List',d.on()); d.key('ArrowRight',' '); check('Space turns one on',d.js("document.querySelector('[role=toolbar] input:checked').value")=='blocks'); d.key('End'); check('End goes to the last',d.on()=='Flagged only',d.on())
    check('a toolbar is one Tab stop',d.js("[...document.querySelectorAll('[role=toolbar] :is(button,input)')].filter(x=>x.tabIndex===0).length")==1)
    d.done('choices')

def places(b):
    d=Desk(b); d.focus('[role=treeitem]'); d.key('ArrowDown'); check('arrows move down a tree',d.until("document.activeElement.ariaLabel==='pages'"),d.on()); d.key('ArrowRight'); check('the right arrow opens a branch',d.attr('[role=treeitem][aria-label=pages]','aria-expanded')=='true'); d.key('ArrowRight'); check('and goes in',d.on()=='parts.css',d.on())
    d.key('ArrowLeft'); check('the left arrow goes out',d.on()=='pages',d.on()); d.key('ArrowLeft'); check('and closes it',d.attr('[role=treeitem][aria-label=pages]','aria-expanded')=='false'); d.key('End'); check('End goes to the last that can be seen',d.on()=='README.md',d.on())
    d.pg.keyboard.type('ki'); check('typing finds one',d.on()=='kit',d.on()); d.key('*'); check('a star opens its neighbours',d.attr('[role=treeitem][aria-label=kit]','aria-expanded')=='true'); check('a tree is one Tab stop',d.js("[...document.querySelectorAll('[role=treeitem]')].filter(x=>x.tabIndex===0).length")==1)
    d.at('[role=treeitem][aria-label=shell] > div').click(); check('a click opens one',d.attr('[role=treeitem][aria-label=shell]','aria-expanded')=='true'); check('where someone is is marked',d.js("document.querySelector('[role=treeitem][aria-current=true]').textContent.trim()")=='Services')
    s='[role=separator][tabindex]'; now=lambda: float(d.attr(s,'aria-valuenow')); d.focus(s); w=d.at('#panes-first').bounding_box()['width']; d.key('ArrowRight'); check('an arrow moves the bar between panes',d.until("document.querySelector('[role=separator][tabindex]').ariaValueNow==='34'") and d.at('#panes-first').bounding_box()['width']>w,now())
    d.key('Shift+ArrowRight'); check('Shift moves it further',now()==44,now()); d.key('Enter'); check('Enter closes the pane',now()==10,now()); d.key('Enter'); check('and brings it back',now()==44,now()); d.key('End'); check('End goes as far as it goes',now()==90,now()); d.at(s).dblclick(); check('two clicks put it back',now()==33,now())
    d.drag(s,100,0); check('it is dragged',45<now()<70,now()); check('it says what it sizes, and which way',(d.attr(s,'aria-controls'),d.attr(s,'aria-orientation'))==('panes-first','vertical'))
    r='[role=region][aria-label=Log]'; d.focus(r); d.key('End'); check('a place that scrolls is named, and scrolls by keys',d.until("document.querySelector('[role=region][aria-label=Log]').scrollTop>0"))
    order="[...document.querySelectorAll('input[name=stage]')].map(x=>x.value).join()"; h='re-order [data-handle]'; d.focus(h); d.key('ArrowDown'); check('an arrow moves an item, and it keeps the focus',d.until(f"{order}==='canary,test,store,live'") and d.on()=='Move Test',(d.js(order),d.on())); check('where it is now is spoken','2 of 4' in d.said(),d.said())
    d.wait(900); n=len(d.posts); d.key('End'); check('End puts it last',d.js(order)=='canary,store,live,test',d.js(order)); d.wait(900); sent=d.posts[-1] if d.posts else ''; check('the new order is sent once',len(d.posts)==n+1==2 and [m for m in re.findall(r'canary|store|live|test',sent)]==['canary','store','live','test'],d.posts)
    d.key('Home','Escape'); check('Escape puts it back',d.js(order)=='canary,store,live,test' and d.on()=='Move Test',(d.js(order),d.on())); d.wait(800); check('and sends nothing',len(d.posts)==2,d.posts)
    d.drag('[aria-label="Move Canary"]',0,90,steps=12); d.wait(100); check('an item is dragged down',d.js(order)=='store,live,canary,test',d.js(order)); d.drag('[aria-label="Move Canary"]',0,-90,steps=12,let_go=False); d.key('Escape'); d.pg.mouse.up(); d.wait(100); check('Escape while dragging puts it back',d.js(order)=='store,live,canary,test',d.js(order)); check('nothing is left lifted',d.js("!document.querySelector('[data-dragging]')"))
    d.done('places')

def layers(b):
    d=Desk(b); tip="tip-over [role=tooltip]"; T='.parts_set tip-over'; shown=f"document.querySelector('{T} [role=tooltip]').matches(':popover-open')"
    TIMED="([by,over])=>{const [a,b]=[by,over].map(x=>document.querySelector(x));a.addEventListener('pointerenter',()=>window.t0=performance.now(),{once:true});b.addEventListener('beforetoggle',()=>window.t1=performance.now(),{once:true})}"
    d.js(TIMED,[T,f'{T} [role=tooltip]']); d.at(f'{T} button').hover(); check('a tip is shown',d.until(shown)); check('after a short wait',450<d.js('t1-t0')<1500,d.js('t1-t0')); a,c=d.at(f'{T} button').bounding_box(),d.at(f'{T} [role=tooltip]').bounding_box(); check('above its button',c['y']+c['height']<=a['y']+2,(a,c)); check('its button is described by it',d.js(f"document.getElementById(document.querySelector('{T} button').getAttribute('aria-describedby')).role")=='tooltip')
    d.at(f'{T} [role=tooltip]').hover(); d.wait(300); check('the pointer can go onto it',d.js(shown)); d.key('Escape'); check('Escape hides it',not d.js(shown)); d.pg.mouse.move(5,5); d.wait(500)
    d.js(f"document.querySelector('{T} button').scrollIntoView()"); d.js("()=>document.querySelector('form[action=\"/toast\"]:not([id]) button').focus()"); d.key('Tab' if NAME!='webkit' else 'Alt+Tab'); check('focus from the keyboard shows it',d.until(shown),d.on()); d.key('Tab' if NAME!='webkit' else 'Alt+Tab'); check('and leaving hides it',d.until('!'+shown))
    C="document.getElementById('person-ana')"; d.js('document.activeElement.blur()'); d.pg.mouse.move(5,5); d.wait(500); d.js(TIMED,['link-peek','#person-ana']); d.at('link-peek a').hover(); check('a card about a link shows what the server sent',d.until(f"{C}.matches(':popover-open')&&{C}.textContent.includes('Platform')"),d.js(f"{C}.textContent")); check('after a longer wait',d.js('t1-t0')>550,d.js('t1-t0')); d.at('#person-ana').hover(); d.wait(500); check('the pointer can go onto it, too',d.js(f"{C}.matches(':popover-open')")); d.pg.mouse.move(5,5); check('it closes after the pointer leaves',d.until(f"!{C}.matches(':popover-open')"))
    d.js("document.querySelector('form[action=\"/toast\"]:not([id]) button').click()"); O="document.querySelector('[data-toasts] output')"; d.until(O); check('a notice is in a region that is always there',d.js("document.querySelector('[data-toasts]').role")=='status'); d.at('[data-toasts] output').hover(); d.wait(5600); check('a notice stays while it is pointed at',d.js(f"!!{O}&&{O}.dataset.leaving===undefined")); d.pg.mouse.move(5,5); check('and leaves after',d.until('!'+O))
    d.focus('button:has-text("Open a dialog")'); d.key('Enter'); check('a dialog opens and takes focus',d.until("document.querySelector('dialog[open]')?.contains(document.activeElement)")); d.key('Escape'); check('Escape closes it, and focus goes back',d.until("document.activeElement.textContent==='Open a dialog'"),d.on())
    d.pg.click('nav a[href="/findings"]'); d.pg.wait_for_url('**/findings'); d.wait(300); check('what an answer leaves out of an island is still there',d.js("[...document.querySelectorAll('tip-over')].every(x=>x.querySelector('[role=tooltip]')?.textContent)"))
    d.done('layers')

def narrow(b):
    d=Desk(b,viewport={'width':390,'height':700}); SHIFT="(el,x)=>{const own=el.closest('link-peek');if(own)own.style.flexBasis='100%';el.style.marginInlineStart=x-el.getBoundingClientRect().left+'px'}"
    def fits(opener,panel,x,y,open):
        d.open(); d.wait(150); by=d.at(opener); by.evaluate(SHIFT,x); d.pg.mouse.move(385,350); d.pg.mouse.wheel(0,round(by.bounding_box()['y']-y)); d.wait(250); open(by); d.until(f"!!document.querySelector('{panel}')?.matches(':popover-open')"); d.wait(300); p,q=by.bounding_box(),d.at(panel).bounding_box()
        return q['x']>=0 and q['y']>=0 and q['x']+q['width']<=390 and q['y']+q['height']<=700 and (q['y']+q['height']<=p['y']+1 or q['y']>=p['y']+p['height']-1),(x,y,p,q)
    def places(name,opener,panel,open=lambda by:by.click()): got=[(y,*fits(opener,panel,x,y,open)) for x,y in ((24,650),(150,650),(250,650),(150,100))]; check(f'{name} stays on a phone and clear of its button',all(g[1] for g in got),[g for g in got if not g[1]])
    places('a menu','[aria-haspopup=menu]:has-text("Options")','[role=menu]:popover-open'); places('a card','link-peek a','#person-ana',lambda by:by.hover())
    tops=d.js("()=>{const all=[...document.querySelectorAll('.segments_item')].slice(0,3);all[0].lastChild.textContent='A label that takes two lines or more';return all.map(l=>{const r=document.createRange();r.selectNodeContents(l);const a=r.getBoundingClientRect(),b=l.getBoundingClientRect();return Math.abs((a.top+a.bottom)-(b.top+b.bottom))/2})}"); check('a short choice is level with one that wraps',len(tops)==3 and max(tops)<=2,tops)
    places('a popover','[popovertarget=demo-about]','#demo-about')
    d.done('a narrow window')

def mirrored(b):
    d=Desk(b); d.js("document.documentElement.dir='rtl'"); d.focus('[role=tab]'); d.key('ArrowLeft'); check('right to left, the left arrow goes on between tabs',d.until("document.activeElement.textContent.trim()==='Checks'"),d.on())
    d.focus('[role=toolbar] button'); d.key('ArrowLeft'); check('and along a toolbar',d.on()=='Roll back',d.on()); s='[role=separator][tabindex]'; d.focus(s); d.key('ArrowLeft'); check('and moves a bar on',d.until("document.querySelector('[role=separator][tabindex]').ariaValueNow==='34'")); x=d.at('#panes-first').bounding_box()['width']; d.drag(s,-60,0); check('which is dragged that way too',d.at('#panes-first').bounding_box()['width']>x+30)
    d.focus('[role=treeitem][aria-label=app]'); d.key('ArrowDown','ArrowLeft'); check('and opens a branch',d.attr('[role=treeitem][aria-label=pages]','aria-expanded')=='true'); opener='[aria-haspopup=menu]:has-text("Options")'; d.focus(opener); d.key('ArrowDown'); d.until("document.activeElement.role==='menuitem'"); d.key('ArrowDown','ArrowDown','ArrowLeft'); d.wait(100); check('and goes into a nested menu',d.on()=='Test',d.on()); d.key('ArrowRight'); check('the right arrow comes out',d.on().startswith('Move to'),d.on()); d.key('Escape')
    t='tag-in input[data-part=input]'; d.focus(t); d.key('ArrowRight'); check('and to the tags before the field',d.on()=='Remove urgent',d.on()); r=d.at('input[name=share]').bounding_box(); d.at('input[name=share]').scroll_into_view_if_needed(); line=d.js("()=>{const l=document.querySelector('slide-ends line').getBoundingClientRect(),t=document.querySelector('slide-ends svg').getBoundingClientRect();return [Math.round(l.right-t.right),l.width/t.width]}"); check('a slider fills from the right',abs(line[0])<=2 and abs(line[1]-.2)<.03,line)
    d.done('right to left')

ALL={'fields':fields,'pickers':pickers,'menus':menus,'choices':choices,'places':places,'layers':layers,'narrow':narrow,'mirrored':mirrored}
def one(name):
    with sync_playwright() as p: b=launch(p); ALL[name](b); b.close()
def main(names):
    subprocess.run(['cargo','run','-q','-p','workbench','--','build'],cwd=ROOT,check=True,stdout=subprocess.DEVNULL); t=time.time()
    s=subprocess.Popen([ROOT/'target/debug/workbench','serve'],cwd=ROOT,env={**os.environ,'PORT':str(PORT),'SURFACE_TEST':'1'},stdout=subprocess.PIPE,text=True)
    if not s.stdout.readline(): sys.exit(f'port {PORT} is not free')
    try:
        def each(n):
            try: r=subprocess.run([sys.executable,__file__,'--one',n],cwd=ROOT,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,timeout=180); return r.stdout,r.returncode
            except subprocess.TimeoutExpired as e: return (e.stdout or b'').decode()+'FAIL stuck for three minutes\n',1
        failed=0
        with ThreadPoolExecutor(MANY) as pool:
            for n,(out,code) in zip(names,pool.map(each,names)): print(f'{n}\n{out}',end='',flush=True); failed+=out.count('FAIL ')+(code!=0 and 'FAIL ' not in out)
        print(f'{failed} failed, {time.time()-t:.0f} s'); sys.exit(bool(failed))
    finally: s.terminate(); s.wait()
if __name__=='__main__':
    if sys.argv[1:2]==['--one']: one(sys.argv[2]); sys.exit(bool(bad))
    main(sys.argv[1:] or list(ALL))
