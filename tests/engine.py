"""Which browser the suites drive: `BROWSER=webkit` or `BROWSER=firefox`, or Chrome when it is not set. Firefox is the one installed on this machine."""
import os,shutil
from pathlib import Path
NAME=os.environ.get('BROWSER','chrome')
# How many browsers a suite opens at once.
MANY=int(os.environ.get('MANY',6 if NAME=='chrome' else 3))
os.environ.setdefault('SURFACE_CLOSE_MS','0')
PORTS={'chrome':0,'webkit':3000,'firefox':2000}[NAME]

def launch(p):
    if NAME=='chrome': return p.chromium.launch(channel='chrome')
    if NAME=='firefox': return p.firefox.launch(channel='moz-firefox')
    if Path(p.webkit.executable_path).exists(): return p.webkit.launch()
    kept=sorted(Path(p.webkit.executable_path).parent.parent.glob('webkit-*/pw_run.sh'))
    return p.webkit.launch(executable_path=kept[-1]) if kept else p.webkit.launch()

def phone(**size):
    """Firefox has no phone mode, so there it is a small touch screen."""
    return dict(size,has_touch=True,**({} if NAME=='firefox' else {'is_mobile':True}))

# What Playwright cannot set up in an installed Firefox: no script, less motion, a touch screen.
_UNTRIED={'firefox':{
    'less motion means none','and does so with no script','on a touch screen the first tap finds its module already there','fields on a touch screen are large enough that Safari does not zoom',
    'someone with no script can book','with no script a build still moves','with no script a draft is a page','with no script the form posts and the refusal renders','filters work with no script','with no script, a note is added and a row brings the form up to date'}}.get(NAME,set())
# `:target-current` marks the outline where a browser has it.
if NAME!='chrome': _UNTRIED.add('the outline follows the scroll with no script')

def result(name,passed,detail=''):
    """One line for a check, and whether it failed."""
    if name in _UNTRIED: return f'SKIP {name}',False
    return (f'PASS {name}',False) if passed else (f'FAIL {name} {detail}',True)

def front(page):
    """Firefox's window can stop being the active one, and then a key does nothing and leaving a field changes nothing."""
    if NAME!='firefox': return
    for _ in range(20):
        page.bring_to_front(); page.wait_for_timeout(50)
        if page.evaluate('document.hasFocus()'): return

def write(field,text):
    """Replaces what a field holds. In Firefox `fill` adds to a number."""
    if NAME!='firefox': return field.fill(text)
    front(field.page); field.focus(); field.evaluate('x=>x.select()'); field.press_sequentially(text)

def clipboard(context,page):
    """How to read what was copied. Only Chrome lets a test read it back."""
    if NAME=='chrome': context.grant_permissions(['clipboard-read','clipboard-write']); return 'navigator.clipboard.readText()'
    page.evaluate("()=>{const real=Clipboard.prototype.writeText;Clipboard.prototype.writeText=function(t){window.copied=t;return real.call(this,t)}}"); return 'window.copied'

def stopped(page,link):
    """Follows a link that the page will hold back. WebKit's driver waits for ever for one of those, until the address changes."""
    if NAME!='webkit': page.click(link); page.wait_for_timeout(200); return
    page.click(link,no_wait_after=True); page.wait_for_timeout(200); page.evaluate("location.hash='held'")

def faults(errors):
    """The errors that matter. WebKit and Firefox report a module as failed when a page is left while it loads; Chrome does not, so it still sees one that is missing. WebKit also reports a live connection that ends that way. Chrome reports a move between pages that it chose not to animate."""
    cut={'webkit':'Importing a module script failed','firefox':'error loading dynamically imported module'}.get(NAME)
    ended=lambda e: NAME=='webkit' and '/surface/live' in e and 'access control' in e
    still=lambda e: NAME=='chrome' and 'ViewTransition opt-in disabled' in e
    return [e for e in errors if not (cut and cut in e) and not ended(e) and not still(e)]

ROOT=Path(__file__).resolve().parent.parent; APP='tests/apps/workbench'; KIT='crates/surface-kit/kit'
def copied(to):
    """The workbench and the kit in a folder where a test may change either."""
    for d in (APP+'/app','crates/surface-kit/blocks',KIT): shutil.copytree(ROOT/d,to/d)
    (to/APP/'surface.json').write_text((ROOT/APP/'surface.json').read_text().replace('"@kit"',f'"../../../{KIT}"').replace('"@blocks"','"../../../crates/surface-kit/blocks"'))
