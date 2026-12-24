use surface_view::{Model, Ty, digest};

/// A view and the type of its data. A shared page may be cached for everyone, so it cannot depend on who reads it.
pub struct Page {
    pub name: &'static str,
    pub ty: Ty,
    pub shared: bool,
    pub letter: bool,
}
pub fn page<T: Model>(name: &'static str) -> Page {
    Page { name, ty: T::ty(), shared: false, letter: false }
}
impl Page {
    pub fn shared(mut self) -> Page {
        self.shared = true;
        self
    }
    /// A message to be sent, which a mail program shows. It has no script and brings its own styles.
    pub fn letter(mut self) -> Page {
        self.letter = true;
        self
    }
    pub(crate) fn mark(&self) -> String {
        digest(format!("{:?}", self.ty).as_bytes())
    }
}

#[diagnostic::on_unimplemented(
    message = "`{Self}` has no view of its own",
    label = "not in the app's `views!`",
    note = "add it there with its view's name, as in `{Self} => \"name\"`"
)]
pub trait Drawn: Model + serde::Serialize {
    const VIEW: &'static str;
}

#[macro_export]
macro_rules! views {
    ($vis:vis fn $all:ident; $($model:ty => $name:literal $($kind:ident)?),+ $(,)?) => {
        $(impl $crate::Drawn for $model { const VIEW: &'static str = $name; })+
        $vis fn $all() -> Vec<$crate::Page> { vec![$($crate::page::<$model>($name)$(.$kind())?),+] }
    };
}
