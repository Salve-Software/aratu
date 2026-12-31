//! The copy of SQLite inside of an app, if a crate of it has one: smaller, and without what most apps do not
//! use.

pub(crate) const PACKAGE: &str = "libsqlite3-sys";
const FLAGS_VARIABLE: &str = "LIBSQLITE3_FLAGS";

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

pub(crate) fn environment() -> Option<(&'static str, String)> {
    let is_chosen = std::env::var_os(FLAGS_VARIABLE).is_some();
    (!is_chosen).then(|| (FLAGS_VARIABLE, FLAGS.join(" ")))
}
