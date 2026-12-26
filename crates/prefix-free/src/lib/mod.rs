use std::fmt::Debug;

mod natural;

pub use natural::U64Description;

pub trait Describe: Debug {
    type Real;
    fn bits(&self) -> impl Iterator<Item = bool>;
    fn length(&self) -> u64;
}

pub trait IntoDescribe {
    type D: Describe;
    fn into_describe(&self) -> Self::D;
}

pub trait Construct {
    fn construct<D: Describe<Real = Self>>(description: D);
}
