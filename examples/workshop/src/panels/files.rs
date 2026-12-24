use crate::{models::*, registry::Entry};

pub fn entry() -> Entry {
    Entry {
        id: "files",
        label: "Photos and papers",
        icon: Icon::Paperclip,
        order: 7,
        opens: Opens::Panel,
        applies: |_| true,
        count: |a| a.job.files.len() as u32,
        draw: |a| {
            a.ask.view(
                "files",
                &Files {
                    path: a.path.clone(),
                    refusal: a.refusal.into(),
                    files: a
                        .job
                        .files
                        .iter()
                        .map(|f| FileRow { id: f.id.clone(), name: f.name.clone(), size: size(f.bytes.len()), at: f.at })
                        .collect(),
                },
            )
        },
    }
}
fn size(n: usize) -> String {
    if n < 1_000_000 { format!("{} kB", n.div_ceil(1000)) } else { format!("{:.1} MB", n as f64 / 1e6) }
}
