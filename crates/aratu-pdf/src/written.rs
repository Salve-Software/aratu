//! Documents that a test writes by hand.

pub(crate) struct Written {
    size: [f32; 2],
    crop: Option<[f32; 4]>,
    turn: u32,
    content: &'static str,
}

impl Written {
    pub(crate) fn new(size: [f32; 2]) -> Self {
        Self {
            size,
            crop: None,
            turn: 0,
            content: "",
        }
    }

    pub(crate) fn turned(self, turn: u32) -> Self {
        Self { turn, ..self }
    }

    pub(crate) fn cropped(self, corners: [f32; 4]) -> Self {
        Self {
            crop: Some(corners),
            ..self
        }
    }

    pub(crate) fn with(self, content: &'static str) -> Self {
        Self { content, ..self }
    }
}

pub(crate) fn written(pages: &[Written]) -> Vec<u8> {
    let kids: Vec<String> = (0..pages.len())
        .map(|page| format!("{} 0 R", 4 + 2 * page))
        .collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!(
            "<< /Type /Pages /Count {} /Kids [{}] >>",
            pages.len(),
            kids.join(" ")
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
    ];
    for page in pages {
        let [width, height] = page.size;
        let crop = page
            .crop
            .map(|[left, bottom, right, top]| format!("/CropBox [{left} {bottom} {right} {top}] "));
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width} {height}] {}/Rotate {} \
             /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
            crop.unwrap_or_default(),
            page.turn,
            objects.len() + 2
        ));
        let content = page.content;
        objects.push(format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ));
    }
    let mut file = b"%PDF-1.4\n".to_vec();
    let mut places = Vec::new();
    for (at, object) in objects.iter().enumerate() {
        places.push(file.len());
        file.extend(format!("{} 0 obj\n{object}\nendobj\n", at + 1).bytes());
    }
    let (table, count) = (file.len(), objects.len() + 1);
    file.extend(format!("xref\n0 {count}\n0000000000 65535 f \n").bytes());
    for place in places {
        file.extend(format!("{place:010} 00000 n \n").bytes());
    }
    let end = format!("<< /Size {count} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n");
    file.extend(b"trailer\n".iter().copied().chain(end.bytes()));
    file
}
