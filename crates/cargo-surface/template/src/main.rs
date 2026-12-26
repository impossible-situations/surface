mod models;

use axum::{
    Form, Router,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
};
use models::{Book, Shelf};
use serde::Deserialize;
use std::sync::{Arc, Mutex};
use surface::{App, Ask, Document, page};
use surface_kit::KIT;

type Books = State<Arc<Mutex<Vec<Book>>>>;

#[derive(Deserialize, Default)]
struct Added {
    title: String,
    author: String,
}

#[derive(Deserialize)]
struct Changed {
    note: String,
    read: Option<String>,
}

fn main() {
    let books = [
        ("The Tide Tables", "Matilda Reid"),
        ("Salt and Timber", "Jonas Berg"),
        ("Snow Diaries", "Mira Holt"),
    ];
    let books = books.iter().enumerate().map(|(i, (title, author))| Book {
        id: (i + 1).to_string(),
        title: title.to_string(),
        author: author.to_string(),
        read: i == 0,
        ..Default::default()
    });
    let books: Arc<Mutex<Vec<Book>>> = Arc::new(Mutex::new(books.collect()));
    let app = App::new(
        env!("CARGO_MANIFEST_DIR"),
        4400,
        vec![page::<Shelf>("shelf"), page::<Book>("book")],
        |_| {
            Router::new()
                .route("/", get(list).post(add))
                .route("/books/{id}", get(show).post(change))
                .with_state(books)
        },
    );
    surface::run(app.library(KIT))
}

fn shelf(ask: &Ask, books: &[Book], sent: Added, error: &str) -> Response {
    let left = books.iter().filter(|b| !b.read).count() as u32;
    let main = ask.view(
        "shelf",
        &Shelf {
            books: books.into(),
            left,
            title: sent.title,
            author: sent.author,
            error: error.into(),
        },
    );
    let doc = Document::titled("Reading list")
        .meta("description", "Books to read and notes on them.")
        .meta("color-scheme", "light dark");
    if error.is_empty() {
        ask.page(&[("main", main)], doc)
    } else {
        ask.refuse(&[("main", main)], doc)
    }
}

async fn list(State(books): Books, ask: Ask) -> Response {
    shelf(&ask, &books.lock().unwrap(), Added::default(), "")
}

async fn add(State(books): Books, ask: Ask, Form(sent): Form<Added>) -> Response {
    let mut books = books.lock().unwrap();
    if books
        .iter()
        .any(|b| b.title.eq_ignore_ascii_case(sent.title.trim()))
    {
        return shelf(&ask, &books, sent, "That book is on the list already");
    }
    let id = (books.len() + 1).to_string();
    books.push(Book {
        id,
        title: sent.title.trim().into(),
        author: sent.author.trim().into(),
        ..Default::default()
    });
    shelf(&ask, &books, Added::default(), "")
}

fn one(ask: &Ask, book: &Book) -> Response {
    let doc = Document::titled(&book.title)
        .meta("description", format!("{} by {}.", book.title, book.author))
        .meta("color-scheme", "light dark");
    ask.page(&[("main", ask.view("book", book))], doc)
}

async fn show(State(books): Books, Path(id): Path<String>, ask: Ask) -> Response {
    match books.lock().unwrap().iter().find(|b| b.id == id) {
        Some(b) => one(&ask, b),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn change(
    State(books): Books,
    Path(id): Path<String>,
    ask: Ask,
    Form(sent): Form<Changed>,
) -> Response {
    let mut books = books.lock().unwrap();
    let Some(book) = books.iter_mut().find(|b| b.id == id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    (book.note, book.read) = (sent.note.trim().into(), sent.read.is_some());
    one(&ask, book)
}
