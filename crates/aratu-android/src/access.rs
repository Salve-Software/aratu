//! Accessibility elements, in the layout that `AccessItem` has in Java.

use jni::sys::jint;

const NONE: jint = -1;

/// The role of an accessibility element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum AccessRole {
    Text = 0,
    Header = 1,
    Button = 2,
    Image = 3,
    TextField = 4,
    Scroll = 5,
    Link = 6,
    Tab = 7,
    TabBar = 8,
}

/// An accessibility element, measured in pixels. `parent` is the index of what holds it. A list has a
/// `table`, of so many rows and columns, and what is in it is in a `cell`.
#[derive(Clone, Debug, PartialEq)]
pub struct AccessItem {
    pub id: i32,
    pub role: AccessRole,
    pub flags: i32,
    pub parent: Option<i32>,
    pub frame: [i32; 4],
    pub scroll: [i32; 2],
    pub selection: [i32; 2],
    pub table: Option<[i32; 2]>,
    pub cell: Option<[i32; 2]>,
    pub label: String,
    pub value: String,
    pub role_name: &'static str,
    pub actions: Vec<String>,
}

impl AccessItem {
    pub const HORIZONTAL: i32 = 1;
    pub const FOCUSED: i32 = 1 << 1;
    pub const PASSWORD: i32 = 1 << 2;
    pub const MULTILINE: i32 = 1 << 3;
    pub const CHECKABLE: i32 = 1 << 4;
    pub const CHECKED: i32 = 1 << 5;
    pub const DISABLED: i32 = 1 << 6;
    pub const SELECTED: i32 = 1 << 7;
    pub const ADJUSTABLE: i32 = 1 << 8;
    pub const MIRRORED: i32 = 1 << 9;

    pub(crate) const TEXTS: usize = 4;

    // The names of the actions go together, one a line.
    pub(crate) fn texts(&self) -> [String; Self::TEXTS] {
        let names = self.actions.iter().map(|name| name.replace('\n', " "));
        let names = names.collect::<Vec<_>>().join("\n");
        let role_name = self.role_name.to_owned();
        [self.label.clone(), self.value.clone(), names, role_name]
    }

    pub(crate) fn numbers(&self) -> [jint; 16] {
        let [left, top, right, bottom] = self.frame;
        let [scroll_offset, max_scroll_offset] = self.scroll;
        let [anchor, cursor] = self.selection;
        let [rows, columns] = self.table.unwrap_or([NONE; 2]);
        let [row, column] = self.cell.unwrap_or([NONE; 2]);
        [
            self.id,
            self.role as jint,
            self.flags,
            self.parent.unwrap_or(NONE),
            left,
            top,
            right,
            bottom,
            scroll_offset,
            max_scroll_offset,
            anchor,
            cursor,
            rows,
            columns,
            row,
            column,
        ]
    }
}
