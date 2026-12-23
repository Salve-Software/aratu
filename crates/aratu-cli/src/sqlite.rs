//! The copy of SQLite inside of an APK, which is smaller without what apps do not use.

pub(crate) const PACKAGE: &str = "libsqlite3-sys";
pub(crate) const FLAGS_VARIABLE: &str = "LIBSQLITE3_FLAGS";

const FLAGS: [&str; 13] = [
    "-USQLITE_ENABLE_API_ARMOR",
    "-USQLITE_ENABLE_COLUMN_METADATA",
    "-USQLITE_ENABLE_DBSTAT_VTAB",
    "-USQLITE_ENABLE_FTS3",
    "-USQLITE_ENABLE_FTS3_PARENTHESIS",
    "-USQLITE_ENABLE_LOAD_EXTENSION",
    "-USQLITE_ENABLE_RTREE",
    "-USQLITE_ENABLE_STAT4",
    "-USQLITE_SOUNDEX",
    "-DSQLITE_DEFAULT_MEMSTATUS=0",
    "-DSQLITE_OMIT_DEPRECATED",
    "-DSQLITE_OMIT_LOAD_EXTENSION",
    "-DSQLITE_OMIT_SHARED_CACHE",
];

pub(crate) fn flags() -> String {
    FLAGS.join(" ")
}

pub(crate) fn optimize_for_size(profile: &str) -> String {
    format!("profile.{profile}.package.{PACKAGE}.opt-level='s'")
}
