use std::borrow::Cow;
use surface_view::{Model, Ty, digest};

#[derive(Clone, Debug)]
pub struct Page {
    pub name: Cow<'static, str>,
    pub ty: Ty,
    pub shared: bool,
    pub letter: bool,
}
pub fn page<T: Model>(name: impl Into<Cow<'static, str>>) -> Page {
    Page { name: name.into(), ty: T::ty(), shared: false, letter: false }
}
impl Page {
    pub fn shared(mut self) -> Page {
        self.shared = true;
        self
    }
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
pub trait ViewModel: Model + serde::Serialize {
    const VIEW: &'static str;
}

#[macro_export]
macro_rules! model {
    ($($i:item)*) => {
        $(
            #[derive($crate::Model, serde::Serialize, serde::Deserialize, Clone, Debug, Default, PartialEq)]
            #[serde(default)]
            $i
        )*
    };
}

#[macro_export]
macro_rules! choice {
    ($($i:item)*) => {
        $(
            #[derive($crate::Model, serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
            #[serde(rename_all = "snake_case")]
            $i
        )*
    };
}

#[macro_export]
macro_rules! views {
    (@impl $model:ty => $name:literal) => {
        impl $crate::ViewModel for $model { const VIEW: &'static str = $name; }
    };
    (@impl use $model:ty => $name:literal) => {};
    ($vis:vis fn $all:ident; $( $($reuse:ident)? $model:ty => $name:literal $($kind:ident)? ),+ $(,)?) => {
        $($crate::views!(@impl $($reuse)? $model => $name);)+
        $vis fn $all() -> Vec<$crate::Page> { vec![$($crate::page::<$model>($name)$(.$kind())?),+] }
    };
}
