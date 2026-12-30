//! The thread that a document has for itself: a page takes some milliseconds to draw, or some hundred, and the reader
//! of Android is for one thread.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use aratu_ui::{Image, Reply, ReplySender, WorkGuard, reply, work_guard};

use crate::{Error, PdfSource};

// The area is in the points of the page from its top left corner: `[left, top, width, height]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Part {
    pub(crate) page: usize,
    pub(crate) area: [f32; 4],
    pub(crate) pixels: [u32; 2],
}

pub(crate) trait Engine: Sized {
    fn open(source: &PdfSource, password: Option<&str>) -> Result<Self, Error>;
    fn sizes(&self) -> Vec<[f32; 2]>;
    fn draw(&self, part: Part) -> Option<Image>;
    fn text(&self, page: usize) -> Option<String>;
}

pub(crate) type Opened = Result<Vec<[f32; 2]>, Error>;

enum Wish {
    Picture(Part, ReplySender<Image>),
    Text(usize, ReplySender<String>),
}

struct Order {
    wish: Wish,
    _guard: WorkGuard,
}

impl Order {
    fn new(wish: Wish) -> Self {
        Self {
            wish,
            _guard: work_guard(),
        }
    }

    fn page(&self) -> usize {
        match self.wish {
            Wish::Picture(part, _) => part.page,
            Wish::Text(page, _) => page,
        }
    }

    fn is_awaited(&self) -> bool {
        match &self.wish {
            Wish::Picture(_, sender) => sender.is_awaited(),
            Wish::Text(_, sender) => sender.is_awaited(),
        }
    }

    fn follow(self, engine: &impl Engine) {
        match self.wish {
            Wish::Picture(part, sender) => {
                if let Some(image) = engine.draw(part) {
                    sender.send(image);
                }
            }
            Wish::Text(page, sender) => sender.send(engine.text(page).unwrap_or_default()),
        }
    }
}

pub(crate) struct Worker {
    orders: Sender<Order>,
    in_sight: Arc<AtomicUsize>,
}

impl Worker {
    pub(crate) fn start<E: Engine>(
        source: PdfSource,
        password: Option<String>,
        opened: ReplySender<Opened>,
    ) -> Self {
        let (orders, received) = channel();
        let in_sight = Arc::<AtomicUsize>::default();
        let seen = Arc::clone(&in_sight);
        let guard = work_guard();
        let work = move || match E::open(&source, password.as_deref()) {
            Ok(engine) => {
                opened.send(Ok(engine.sizes()));
                drop(guard);
                serve(&engine, &received, &seen);
            }
            Err(error) => opened.send(Err(error)),
        };
        let thread = thread::Builder::new().name("aratu-pdf".into());
        let _ = thread.spawn(work);
        Self { orders, in_sight }
    }

    pub(crate) fn look_at(&self, page: usize) {
        self.in_sight.store(page, Ordering::Relaxed);
    }

    pub(crate) fn draw(&self, part: Part) -> Reply<Image> {
        let (sender, drawn) = reply();
        let _ = self.orders.send(Order::new(Wish::Picture(part, sender)));
        drawn
    }

    pub(crate) fn read(&self, page: usize) -> Reply<String> {
        let (sender, text) = reply();
        let _ = self.orders.send(Order::new(Wish::Text(page, sender)));
        text
    }
}

fn serve(engine: &impl Engine, orders: &Receiver<Order>, in_sight: &AtomicUsize) {
    let mut waiting: Vec<Order> = Vec::new();
    loop {
        waiting.extend(orders.try_iter());
        waiting.retain(Order::is_awaited);
        let seen = in_sight.load(Ordering::Relaxed);
        let nearest = waiting.iter().enumerate();
        let nearest = nearest.min_by_key(|(_, order)| order.page().abs_diff(seen));
        if let Some((at, _)) = nearest {
            waiting.remove(at).follow(engine);
        } else if let Ok(order) = orders.recv() {
            waiting.push(order);
        } else {
            return;
        }
    }
}
