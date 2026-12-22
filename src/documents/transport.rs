use super::{MISSING_EPEC, MISSING_QR_CODE, Source, address_block, tax_id_of};
use crate::access_key::AccessKey;
use crate::canvas::{Canvas, LABEL, LABEL_HEIGHT, PADDING};
use crate::code128;
use crate::flow::Setup;
use crate::format;
use crate::geometry::{A4, Rect};
use crate::text::{Align, Style};

pub const VALUE: Style = Style::regular(7.5);
pub const VALUE_BOLD: Style = Style::bold(7.5);

const FIELD_HEIGHT: f32 = 6.4;
const TITLE_HEIGHT: f32 = 9.0;
const BARCODE_HEIGHT: f32 = 18.8;
const BAR_HEIGHT: f32 = 15.2;
const KEY_HEIGHT: f32 = 7.0;
const PORTAL_HEIGHT: f32 = 3.4;
const PROTOCOL_HEIGHT: f32 = 10.0;
const HEADER_HEIGHT: f32 = TITLE_HEIGHT + FIELD_HEIGHT + BARCODE_HEIGHT + KEY_HEIGHT + PORTAL_HEIGHT + PROTOCOL_HEIGHT;
const HEADER_GAP: f32 = 1.2;
const ISSUER_WIDTH: f32 = 37.0;
const KEY_WIDTH: f32 = 131.0;
const QR_WIDTH: f32 = 32.0;
const QR_MARGIN: f32 = 3.2;
const QUIET_MODULES: f32 = 10.0;
const QR_CODE_REQUIRED_SINCE: &str = "2019-10-07";

pub const SETUP: Setup = Setup {
    paper: A4,
    content: Rect::new(5.0, 5.0, 200.0, 287.0),
    header_height: HEADER_HEIGHT + FIELD_HEIGHT + HEADER_GAP,
    first_page_extra: 0.0,
    field_height: FIELD_HEIGHT,
    value_points: VALUE.points,
    body_points: 6.0,
};

pub type Cell = (&'static str, String, f32);

pub struct Header<'a> {
    pub acronym: &'static str,
    pub description: &'static str,
    pub number: String,
    pub modal: &'a str,
    pub barcode_label: &'static str,
    pub portal: &'static str,
    pub contingency: String,
    pub qr_code: &'a str,
    pub identity: Vec<Cell>,
    pub operation: Vec<Cell>,
}

impl Header<'_> {
    pub fn draw(&self, canvas: &mut Canvas, source: &Source, page: usize, total: usize) {
        let mut area = SETUP.content;
        let main = area.take_top(HEADER_HEIGHT).columns(&[ISSUER_WIDTH, KEY_WIDTH, QR_WIDTH]);
        draw_issuer(canvas, main[0], source);
        self.draw_key(canvas, main[1], source, page, total);
        self.draw_modal(canvas, main[2], source);
        draw_cells(canvas, area.take_top(FIELD_HEIGHT), &self.operation);
    }

    fn draw_key(&self, canvas: &mut Canvas, mut area: Rect, source: &Source, page: usize, total: usize) {
        let title = area.take_top(TITLE_HEIGHT);
        canvas.frame(title);
        let mut title = title.inset(1.0, 0.3);
        canvas.line(title.take_top(5.0), self.acronym, Style::bold(12.0), Align::Center);
        canvas.line(title, self.description, VALUE, Align::Center);

        let ide = source.info.at("ide");
        let mut identity = vec![
            ("MODELO", ide.text("mod").to_owned(), 11.0),
            ("SÉRIE", format::series(ide.text("serie")), 10.0),
            ("NÚMERO", self.number.clone(), 21.0),
            ("FL", format!("{page}/{total}"), 14.0),
            ("DATA E HORA DE EMISSÃO", format::date_time(ide.text("dhEmi")), 36.0),
        ];
        identity.extend_from_slice(&self.identity);
        draw_cells(canvas, area.take_top(FIELD_HEIGHT), &identity);

        let mut barcode = area.take_top(BARCODE_HEIGHT);
        canvas.frame(barcode);
        let label = Rect::new(barcode.x + PADDING, barcode.y + 0.2, barcode.width - 2.0 * PADDING, LABEL_HEIGHT);
        canvas.line(label, self.barcode_label, LABEL, Align::Left);
        barcode.take_top(BARCODE_HEIGHT - BAR_HEIGHT - 0.4);
        if let Some(key) = source.key() {
            let modules = code128::encode(key.as_str()).into_iter().map(f32::from).sum::<f32>();
            let quiet = barcode.width * QUIET_MODULES / (modules + 2.0 * QUIET_MODULES);
            canvas.barcode(Rect { height: BAR_HEIGHT, ..barcode.inset(quiet, 0.0) }, key.as_str());
        }
        canvas.labeled(
            area.take_top(KEY_HEIGHT),
            "CHAVE DE ACESSO",
            &source.key_text(),
            Align::Center,
            Style::bold(9.0),
        );

        let portal = area.take_top(PORTAL_HEIGHT);
        canvas.frame(portal);
        canvas.line(portal.inset(PADDING, 0.2), self.portal, VALUE, Align::Center);
        self.draw_protocol(canvas, area, source);
    }

    fn draw_protocol(&self, canvas: &mut Canvas, area: Rect, source: &Source) {
        let protocol = source.protocol_text();
        let notice = source.notice().unwrap_or_default();
        let notice = format::join([notice.as_str(), &self.contingency], "\n");
        if notice.is_empty() {
            canvas.labeled(area, "PROTOCOLO DE AUTORIZAÇÃO DE USO", &protocol, Align::Center, Style::bold(9.0));
            return;
        }
        canvas.frame(area);
        let is_epec = source.document.name() != "MDFe" && source.info.text("ide/tpEmis") == "4";
        let protocol = if is_epec && protocol.is_empty() { MISSING_EPEC.to_owned() } else { protocol };
        let mut inner = area.inset(PADDING, 0.2);
        if !protocol.is_empty() {
            let notice_area = inner.take_top(inner.height - 3.2);
            canvas.line(inner, &format!("PROTOCOLO: {protocol}"), VALUE, Align::Center);
            inner = notice_area;
        }
        canvas.paragraph(inner, &notice, Style::bold(8.0), Align::Center);
    }

    fn draw_modal(&self, canvas: &mut Canvas, mut area: Rect, source: &Source) {
        let code = area.take_top(QR_WIDTH);
        canvas.frame(code);
        let inner = code.inset(QR_MARGIN, QR_MARGIN);
        canvas.qr_code(inner, self.qr_code);
        if self.qr_code.is_empty() && source.info.text("ide/dhEmi") >= QR_CODE_REQUIRED_SINCE {
            canvas.paragraph(inner, MISSING_QR_CODE, Style::bold(8.0), Align::Center);
        }
        canvas.frame(area);
        let mut inner = area.inset(PADDING, 0.4);
        canvas.line(inner.take_top(LABEL_HEIGHT), "MODAL", LABEL, Align::Left);
        canvas.paragraph(inner, self.modal, Style::bold(10.0), Align::Center);
    }
}

fn draw_cells(canvas: &mut Canvas, area: Rect, cells: &[Cell]) {
    let weights: Vec<f32> = cells.iter().map(|(_, _, weight)| *weight).collect();
    for ((label, value, _), area) in cells.iter().zip(area.columns(&weights)) {
        canvas.labeled(area, label, value, Align::Left, VALUE_BOLD);
    }
}

fn draw_issuer(canvas: &mut Canvas, area: Rect, source: &Source) {
    canvas.frame(area);
    let issuer = source.info.at("emit");
    let mut rest = area.inset(1.0, 1.0);
    canvas.paragraph(rest.take_top(16.0), issuer.text("xNome"), Style::bold(9.0), Align::Center);
    let tax_id = format!("CNPJ/CPF: {}", tax_id_of(issuer));
    let registration = match issuer.text("IE") {
        "" => String::new(),
        number => format!("IE: {number}"),
    };
    let details = format::join([&*address_block(issuer.at("enderEmit")), &tax_id, &registration], "\n");
    canvas.paragraph(rest, &details, VALUE, Align::Center);
}

pub fn key_cells(value: &str) -> [String; 4] {
    match AccessKey::parse(value) {
        Some(key) => [issuer_of(&key), key.series(), key.number(), key.grouped()],
        None => [String::new(), String::new(), String::new(), value.to_owned()],
    }
}

fn issuer_of(key: &AccessKey) -> String {
    match key.issuer() {
        "" => "NF-e avulsa".to_owned(),
        issuer => format::tax_id(issuer),
    }
}
