# Reads and live pages

How the framework decides what to read, what to draw again and which open pages to tell.

## Reading only what is needed

A handler reads what its page needs, in whatever shape the service offers. The framework decides which of those reads have to be made.

```rust
let members = ask.read(format!("members {site}")).told(format!("site/{site}/members")).get(|| api.members(site)).await?;
```

| On a read | Says |
| --- | --- |
| Nothing | It is made each time |
| `.told(topic)` | It is right until that topic changes. A read can name several |
| `.ttl(duration)` | How long to trust a read, whether changes are heard or not |
| `.shared()` | It is the same for everyone. Without it, it is kept for the person named with `ask.as_user` |
| `.weight(bytes)` | About how much memory it takes, for the limit in `Settings::cache_bytes` |

After a write, `ask.changed(["site/12/members"]).await` says what is out of date. Whoever made the change never sees the page from before it, whichever copy answers next.

Two parts of a page that want the same thing get one answer, and so do people who ask at the same moment. Ask for things together with `try_join!`: `rounds` in the `Server-Timing` header counts how many times a page waited for one read before it began another.

### Pages made of parts

```rust
ask.show(Document { title: "Stock".into(), ..Default::default() })
    .part_of("sidebar", section, || sidebar(ask, section))
    .frame("main", (), |p| ask.view("stock", &StockPage { goods: p.of("goods"), picked: p.of("picked") }))
    .part_of("goods", (), || goods(ask)).shared()
    .part_of("picked", (), || picked(ask))
    .live().send().await
```

- An open page holds a receipt for each part: which drawing it is, and what has to be unchanged for it to be right. A part that still stands is neither read for nor drawn.
- `part` depends on the whole address, and `part_of` only on what it is given. A part drawn for one person has to get anything personal from a read or from what it is given.
- A `frame` stands around the parts after it, and they change without it.
- `.shared()` draws a part once for everyone who asks. One that read something personal is drawn for each, and says so.
- `.live()` keeps the page up to date while it is open. When a topic changes, the server asks the page again for only the parts that read it.
- A save answers with `ask.answer().toast("Saved").refresh_or("/stock").await`, which redraws the parts of the page the person is on that the save changed. With no script it redirects.
- `ask.until(moment)` in a part says when it stops being right by itself.

`SURFACE_PROVE=1` makes every part again with nothing kept, and prints `STALE` with the names of the reads when one was wrong. It waits for every earlier change to be heard first, and says so when it could not prove a part in time. `tests/reads.py` runs with it, and any browser suite can.

Work that no request asked for, such as a job, says what it changed with `surface.changed(["stock"]).await`.

### Pages finished later

A page that is the same for everyone but for a price or a bag can be drawn once and finished for each request.

```rust
let kept = ask.keep("plant 7").told("plant/7").draw(|| async { Ok(PlantPage { price: Later::Named("price/7".into()), ..plant }) }).await?;
let view = ask.finish(&kept, &known);
```

- A value that is only named leaves behind the piece of the view that prints it, with the few values the piece needs. `if` and `each` around it work as they always do.
- `kept.names()` says what is still wanted, so a handler reads that and nothing else.
- No state is drawn ahead, and what a search engine reads is right when it reads it.
- Times are always finished later, because they print for the reader.

### Who tells of changes

| `Settings::changes` | For |
| --- | --- |
| Left out | A program with no way to hear of changes made elsewhere. A read is kept only as long as `.ttl` says |
| `Changes::alone()` | One copy that is the only thing changing its data |
| `Changes::from(Memory::default())` | In-process copies sharing one log, from `crates/surface-changes` (`memory` feature) |
| `Changes::from(Postgres::new(url, tls)?)` | Several copies on one database, from `crates/surface-changes` (`postgres` feature) |
| `Changes::from(Valkey::new(url, tls)?)` | Several copies coordinating through Valkey Streams, from `crates/surface-changes` (`valkey` feature) |
| `Changes::from(source)` | Anything else that implements `Source`, such as a service followed over HTTP. `Log` is what that service would keep |

With Postgres, run `surface_changes::postgres::SCHEMA` in the app's own migrations, and announce a change in the transaction that makes it:

    select surface_changed('site/12/members', 'site/12/audit');

- Both `surface_epoch` and `surface_changes` are `UNLOGGED` tables to avoid WAL write overhead. After an unclean crash or standby promotion, Postgres truncates both tables and the next listener mints a fresh epoch, invalidating every copy's cache cleanly.
- A change that rolls back is never told, and one that commits inserts the topics and notifies listeners via `pg_notify`.
- It needs a connection of its own to the primary that is not through a transaction pooler.
- A transaction that stays open holds back news of every change made after it began. Whoever made a change still sees it.
- Clear old changes with `select surface_clear('1 day')`.
- Each copy checks what it holds in its own memory, so nothing is asked over the network to find that a page is still right. When a copy stops hearing, it trusts nothing told and reads again.
- Give every copy the same `Settings::outline_key`, so each knows what the others have sent.

With Valkey, `ask.changed([...]).await` and `surface.changed([...]).await` publish directly to the stream. If Valkey restarts without persistence or evicts keys, a fresh epoch is minted and every copy invalidates its cache cleanly.

Reads are kept in each copy, not in a shared store. An ordinary database query takes about as long as asking a key-value store, so a shared one would pay only for slow reads, and only for the first in each copy.

## Live pages

A page of parts with `.live()` needs nothing more. A `Feed` is for a page where single rows change many times a second, or where guesses have to be matched to what came of them.

`stream="/board/live?at={at}"` keeps an element's page up to date while it is on screen. The app sends what happened to a `Feed`, and the feed draws it for each reader:

    a.board.send(Board::Changed(id, key));
    a.board.stream(ask, move |ask, what| told(ask, what))

- `at` is the feed's place, read before the page's data. A page that was away gets what it missed, or asks for the page again if that is too long ago.
- Send while you still hold the lock on what changed. Otherwise two changes can be told in the opposite order to how they happened, and open pages keep the wrong one until they are loaded again.
- `region`, `insert`, `move_item`, `remove` and `text` change one thing each. `by(key)` names the request a change came from, so the page that guessed it does not show it twice.
- A hidden page closes its stream.
- A feed lives in one process. With several copies, use a page of parts with `.live()`, which hears of changes wherever they are made.

## Answers that leave out what has not changed

An answer usually redraws a whole region. The server remembers a fingerprint of each element with an `id` or a `data-key` in what it sent, and a page says which version it holds. What has not changed is then left out. Nothing has to be written for this, and more keys leave more out.

It never changes what is shown. A page the server does not know, because another copy drew it or too much time has passed, is sent everything. A browser that finds something missing asks for the page again. A region with a stream or a live view in it is always sent whole.
