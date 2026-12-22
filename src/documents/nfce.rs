use super::{MISSING_EPEC, MISSING_KEY, MISSING_QR_CODE, Source, address_block, tax_id_of};
use crate::canvas::{Canvas, Document, STROKE};
use crate::flow::{Flow, Setup};
use crate::format;
use crate::geometry::{Rect, Size};
use crate::text::{Align, Fonts, Style};
use crate::xml::Element;

const PAPER: Size = Size { width: 80.0, height: 297.0 };
const CONTENT: Rect = Rect::new(3.0, 4.0, 74.0, 285.0);
const QR_AREA: f32 = 40.0;
const QR_CLEARANCE: f32 = QR_AREA / 10.0;
const GAP: f32 = 1.0;
const FOLIO_HEIGHT: f32 = 3.0;

const ISSUER: Style = Style::bold(9.0);
const BODY: Style = Style::regular(7.0);
const TITLE: Style = Style::bold(6.0);
const NOTE: Style = Style::regular(6.0);
const TOTAL: Style = Style::regular(7.5);
const EMPHASIS: Style = Style::bold(8.5);

const THREE_HOURS_BEHIND: &str = "0000-00-00T00:00:00-03:00";
const FOUR_HOURS_BEHIND: &str = "0000-00-00T00:00:00-04:00";
const FIVE_HOURS_BEHIND: &str = "0000-00-00T00:00:00-05:00";
const LAST_SUMMER_TIME_END: &str = "2019-02-17";
const TEST_ENVIRONMENT: &str = "EMITIDA EM AMBIENTE DE HOMOLOGAÇÃO – SEM VALOR FISCAL";
const RECEIPT: Wording = Wording {
    acronym: "NFC-e",
    name: "Documento Auxiliar da Nota Fiscal de Consumidor Eletrônica",
    epec: "DANFE NFC-e impresso em contingência - EPEC regularmente recebido pela administração tributária autorizadora",
    contingencies: &["9"],
};
const SIMPLIFIED_INVOICE: Wording = Wording {
    acronym: "NF-e",
    name: "DANFE Simplificado Tipo 2",
    epec: "DANFE impresso em contingência – EPEC regularmente recebida pela Receita Federal do Brasil",
    contingencies: &["2", "4", "5", "9"],
};
const INFORMATIVE_TAXES: [(&str, &str); 9] = [
    ("IBS R$", "IBSCBSTot/gIBS/vIBS"),
    ("CBS R$", "IBSCBSTot/gCBS/vCBS"),
    ("IS R$", "ISTot/vIS"),
    ("IBS monofásico R$", "IBSCBSTot/gMono/vIBSMono"),
    ("CBS monofásica R$", "IBSCBSTot/gMono/vCBSMono"),
    ("IBS monofásico por retenção R$", "IBSCBSTot/gMono/vIBSMonoReten"),
    ("CBS monofásica por retenção R$", "IBSCBSTot/gMono/vCBSMonoReten"),
    ("IBS do Simples Nacional R$", "IBSCBSTot/gTribSN/vIBSSN"),
    ("CBS do Simples Nacional R$", "IBSCBSTot/gTribSN/vCBSSN"),
];

struct Wording {
    acronym: &'static str,
    name: &'static str,
    epec: &'static str,
    contingencies: &'static [&'static str],
}

struct Pen<'c, 'a> {
    canvas: &'c mut Canvas<'a>,
    y: f32,
}

impl Pen<'_, '_> {
    fn text(&mut self, text: &str, style: Style, align: Align) {
        if !text.is_empty() {
            let height = self.canvas.fonts.paragraph(text, style, CONTENT.width, align).height;
            self.canvas.top_paragraph(self.area(f32::MAX), text, style, align);
            self.y += height;
        }
    }

    fn centered(&mut self, text: &str, style: Style) {
        self.text(text, style, Align::Center);
    }

    fn pair(&mut self, label: &str, value: &str, style: Style) {
        let columns = self.area(self.canvas.fonts.line_height(style)).columns(&[2.0, 1.0]);
        let height = self.canvas.fonts.paragraph(label, style, columns[0].width, Align::Left).height;
        self.canvas.top_paragraph(Rect { height: f32::MAX, ..columns[0] }, label, style, Align::Left);
        self.canvas.line(columns[1], value, style, Align::Right);
        self.y += height;
    }

    fn rule(&mut self) {
        self.canvas.horizontal(CONTENT.x, self.y + GAP, CONTENT.width, STROKE);
        self.y += 2.0 * GAP;
    }

    fn qr_code(&mut self, content: &str) {
        let x = CONTENT.x + (CONTENT.width - QR_AREA) / 2.0;
        let area = Rect::new(x, self.y, QR_AREA, QR_AREA).inset(QR_CLEARANCE, QR_CLEARANCE);
        if self.canvas.qr_code(area, content) {
            self.y += QR_AREA;
        } else {
            self.rule();
            self.centered(MISSING_QR_CODE, EMPHASIS);
        }
    }

    fn area(&self, height: f32) -> Rect {
        Rect::new(CONTENT.x, self.y, CONTENT.width, height)
    }
}

pub fn render(source: &Source, fonts: &Fonts) -> Document {
    let info = source.info;
    let setup = Setup {
        paper: PAPER,
        content: CONTENT,
        header_height: measure(fonts, |pen| header(pen, source)),
        first_page_extra: 0.0,
        field_height: 0.0,
        value_points: 0.0,
        body_points: BODY.points,
    };
    let mut flow = Flow::new(fonts, setup);

    items(&mut flow, fonts, info);
    totals(&mut flow, fonts, info);
    division(&mut flow, fonts, |pen| key_lookup(pen, source));
    division(&mut flow, fonts, |pen| consumer(pen, info));
    division(&mut flow, fonts, |pen| identification(pen, source));
    division(&mut flow, fonts, |pen| pen.qr_code(source.document.text("infNFeSupl/qrCode")));
    let notice = if source.is_test() { Some(TEST_ENVIRONMENT.to_owned()) } else { source.notice() };
    if let Some(notice) = &notice {
        division(&mut flow, fonts, |pen| {
            pen.rule();
            pen.centered(notice, EMPHASIS);
            if source.is_test() {
                pen.centered(source.situation().unwrap_or_default(), EMPHASIS);
            }
        });
    }
    if info.text("ide/tpEmis") == "4" && !is_authorized(source) {
        division(&mut flow, fonts, |pen| {
            pen.rule();
            pen.centered(wording(source).epec, BODY);
            pen.centered(&format!("Protocolo do EPEC: {MISSING_EPEC}"), BODY);
            pen.centered(&format!("Início da contingência: {}", local_time(source, info.text("ide/dhCont"))), BODY);
        });
    }
    for text in source.protocol.all("xMsg") {
        message(&mut flow, fonts, text.value());
    }
    message(&mut flow, fonts, info.text("infAdic/infAdFisco"));
    let taxes = info.text("total/ICMSTot/vTotTrib");
    if !format::is_zero(taxes) {
        let taxes = format::money(taxes);
        message(&mut flow, fonts, &format!("Tributos Totais Incidentes (Lei Federal 12.741/2012): R$ {taxes}"));
    }
    message(&mut flow, fonts, info.text("infAdic/infCpl"));

    let number = format::document_number(info.text("ide/nNF"));
    let title = format!("{} {number} - {}", wording(source).acronym, info.text("emit/xNome"));
    let mut document = flow.finish_roll(title, |canvas, page, total| {
        header(&mut Pen { canvas, y: CONTENT.y }, source);
        if total > 1 {
            let area = Rect::new(CONTENT.x, CONTENT.bottom(), CONTENT.width, FOLIO_HEIGHT);
            canvas.line(area, &format!("Folha {page}/{total}"), TITLE, Align::Right);
        }
    });
    if document.pages.len() > 1 {
        document.content.height += FOLIO_HEIGHT;
    }
    document
}

fn wording(source: &Source) -> &'static Wording {
    if source.info.text("ide/mod") == "55" { &SIMPLIFIED_INVOICE } else { &RECEIPT }
}

fn measure(fonts: &Fonts, draw: impl FnOnce(&mut Pen)) -> f32 {
    let mut pen = Pen { canvas: &mut Canvas::new(fonts), y: 0.0 };
    draw(&mut pen);
    pen.y
}

fn division(flow: &mut Flow, fonts: &Fonts, draw: impl Fn(&mut Pen)) {
    let area = flow.place(measure(fonts, &draw));
    draw(&mut Pen { canvas: flow.canvas(), y: area.y });
}

fn message(flow: &mut Flow, fonts: &Fonts, text: &str) {
    let height = fonts.line_height(BODY);
    for (index, line) in fonts.lines(text, BODY, CONTENT.width).iter().enumerate() {
        division(flow, fonts, |pen| {
            if index == 0 {
                pen.rule();
            }
            pen.canvas.line(pen.area(height), line, BODY, Align::Left);
            pen.y += height;
        });
    }
}

fn is_contingency(source: &Source) -> bool {
    wording(source).contingencies.contains(&source.info.text("ide/tpEmis"))
}

fn is_authorized(source: &Source) -> bool {
    !source.protocol.text("nProt").is_empty()
}

fn contingency(pen: &mut Pen, source: &Source) {
    pen.rule();
    pen.centered("EMITIDA EM CONTINGÊNCIA", EMPHASIS);
    if !source.protocol.exists() {
        pen.centered("Pendente de autorização", EMPHASIS);
    }
}

fn header(pen: &mut Pen, source: &Source) {
    let issuer = source.info.at("emit");
    pen.centered(issuer.text("xNome"), ISSUER);
    let label = if issuer.at("CPF").exists() { "CPF" } else { "CNPJ" };
    let registration = issuer.text("IE");
    let registration = if registration.is_empty() { String::new() } else { format!("IE: {registration}") };
    pen.centered(&format::join([&*format!("{label}: {}", tax_id_of(issuer)), &registration], "   "), BODY);
    pen.centered(&single_line_address(issuer.at("enderEmit")), BODY);
    pen.y += GAP;
    pen.centered(wording(source).name, BODY);
    if is_contingency(source) {
        contingency(pen, source);
    }
    pen.y += GAP;
}

fn single_line_address(address: Element) -> String {
    address_block(address).replace('\n', " - ")
}

fn items(flow: &mut Flow, fonts: &Fonts, info: Element) {
    let mut bottom = f32::INFINITY;
    for item in info.all("det") {
        let height = measure(fonts, |pen| draw_item(pen, item));
        let titled = bottom + height > CONTENT.bottom();
        let draw = |pen: &mut Pen| {
            if titled {
                pen.rule();
                pen.text("#   CÓDIGO   DESCRIÇÃO", TITLE, Align::Left);
                pen.pair("      QTDE   UN   ×   VALOR UNIT. R$", "VALOR TOTAL R$", TITLE);
                pen.rule();
            }
            draw_item(pen, item);
        };
        let area = flow.place(measure(fonts, draw));
        draw(&mut Pen { canvas: flow.canvas(), y: area.y });
        bottom = area.bottom();
    }
}

fn draw_item(pen: &mut Pen, item: Element) {
    let product = item.at("prod");
    let name = format::join([item.attribute("nItem"), product.text("cProd"), product.text("xProd")], "   ");
    pen.text(&name, BODY, Align::Left);
    let quantity = format::quantity(product.text("qCom"));
    let unit_price = format::unit_price(product.text("vUnCom"));
    let detail = format!("      {quantity}   {}   ×   {unit_price}", product.text("uCom"));
    pen.pair(&detail, &format::money(product.text("vProd")), BODY);
    pen.text(item.text("infAdProd"), NOTE, Align::Left);
    pen.y += 0.5;
}

fn totals(flow: &mut Flow, fonts: &Fonts, info: Element) {
    let total = info.at("total");
    let adjustments = [
        ("Serviços R$", "ISSQNtot/vServ"),
        ("Frete R$", "ICMSTot/vFrete"),
        ("Seguro R$", "ICMSTot/vSeg"),
        ("Outras despesas R$", "ICMSTot/vOutro"),
        ("Desconto R$", "ICMSTot/vDesc"),
    ];
    let exempted = deducted_exemption(info);
    division(flow, fonts, |pen| {
        pen.rule();
        pen.pair("Qtde. Total de Itens", &info.all("det").count().to_string(), TOTAL);
        pen.pair("Valor Total R$", &format::money(total.text("ICMSTot/vProd")), TOTAL);
        nonzero_amounts(pen, total, &adjustments);
        if !format::is_zero(&exempted) {
            pen.pair("ICMS desonerado R$", &format::money(&exempted), TOTAL);
        }
        pen.pair("Valor a Pagar R$", &format::money(total.first_text(&["vNFTot", "ICMSTot/vNF"])), EMPHASIS);
        pen.y += GAP;
        pen.pair("FORMA DE PAGAMENTO", "VALOR PAGO R$", TITLE);
    });
    let payments =
        info.all("pag").flat_map(|group| group.all("detPag").chain(group.at("tPag").exists().then_some(group)));
    for payment in payments {
        let method = match (payment.text("tPag"), payment.text("xPag")) {
            ("99", description) if !description.is_empty() => description,
            (code, _) => payment_method(code),
        };
        division(flow, fonts, |pen| pen.pair(method, &format::money(payment.text("vPag")), TOTAL));
    }
    let change = info.text("pag/vTroco");
    if !change.is_empty() {
        division(flow, fonts, |pen| pen.pair("Troco R$", &format::money(change), TOTAL));
    }

    if INFORMATIVE_TAXES.iter().any(|(_, path)| !format::is_zero(total.text(path))) {
        division(flow, fonts, |pen| {
            pen.y += GAP;
            pen.text("TRIBUTOS MERAMENTE INFORMATIVOS", TITLE, Align::Left);
            nonzero_amounts(pen, total, &INFORMATIVE_TAXES);
        });
    }
}

fn deducted_exemption(info: Element) -> String {
    let total = info
        .all("det")
        .flat_map(|item| item.at("imposto/ICMS").children())
        .filter(|tax| tax.text("indDeduzDeson") == "1")
        .try_fold(0_u64, |sum, tax| sum.checked_add(cents(tax.text("vICMSDeson"))?));
    total.map_or_else(String::new, |total| format!("{}.{:02}", total / 100, total % 100))
}

fn cents(value: &str) -> Option<u64> {
    let (integer, fraction) = value.split_once('.').unwrap_or((value, ""));
    (fraction.len() <= 2).then(|| format!("{integer}{fraction:0<2}").parse().ok()).flatten()
}

fn nonzero_amounts(pen: &mut Pen, parent: Element, amounts: &[(&str, &str)]) {
    for (label, path) in amounts {
        let value = parent.text(path);
        if !format::is_zero(value) {
            pen.pair(label, &format::money(value), TOTAL);
        }
    }
}

fn payment_method(code: &str) -> &str {
    match code {
        "01" => "Dinheiro",
        "02" => "Cheque",
        "03" => "Cartão de Crédito",
        "04" => "Cartão de Débito",
        "05" => "Cartão da Loja (Private Label), Crediário Digital, Outros Crediários",
        "10" => "Vale Alimentação",
        "11" => "Vale Refeição",
        "12" => "Vale Presente",
        "13" => "Vale Combustível",
        "14" => "Duplicata Mercantil",
        "15" => "Boleto Bancário",
        "16" => "Depósito Bancário",
        "17" => "Pagamento Instantâneo (PIX) - Dinâmico",
        "18" => "TED (Transferência Eletrônica Disponível)",
        "19" => "Programa de fidelidade, Cashback, Crédito Virtual",
        "20" => "Pagamento Instantâneo (PIX) - Estático",
        "21" => "Crédito em Loja",
        "22" => "Pagamento Eletrônico não Informado - falha de hardware do sistema emissor",
        "23" => "Pagamento Instantâneo (PIX) - Automático",
        "24" => "TEF - \"Book Transfer\"",
        "90" => "Sem Pagamento",
        "91" => "Pagamento Posterior",
        "99" => "Outros",
        other => other,
    }
}

fn key_lookup(pen: &mut Pen, source: &Source) {
    pen.rule();
    match source.document.text("infNFeSupl/urlChave") {
        "" => pen.centered("CHAVE DE ACESSO", BODY),
        url => {
            pen.centered("Consulte pela Chave de Acesso em", BODY);
            pen.centered(url, BODY);
        }
    }
    let key = source.key_text();
    pen.centered(&key, if key == MISSING_KEY { EMPHASIS } else { BODY });
}

fn consumer(pen: &mut Pen, info: Element) {
    let person = info.at("dest");
    let identified = [("CNPJ", "CNPJ"), ("CPF", "CPF"), ("idEstrangeiro", "Id. Estrangeiro")]
        .into_iter()
        .find(|(tag, _)| !person.text(tag).is_empty());
    let name = person.text("xNome");
    pen.rule();
    match identified {
        Some((_, label)) => {
            pen.centered(&format!("CONSUMIDOR {label}: {}", tax_id_of(person)), BODY);
            pen.centered(name, BODY);
        }
        None if name.is_empty() => pen.centered("CONSUMIDOR NÃO IDENTIFICADO", BODY),
        None => pen.centered(&format!("CONSUMIDOR: {name}"), BODY),
    }
    let delivery = info.first_of(&["entrega", "dest/enderDest"]);
    if info.text("ide/indPres") == "4" && delivery.exists() {
        let receiver = info.text("entrega/xNome");
        let receiver = if receiver == name { "" } else { receiver };
        let destination = format::join([receiver, &single_line_address(delivery)], " - ");
        pen.centered(&format!("Endereço de entrega: {destination}"), BODY);
    } else {
        pen.centered(&single_line_address(person.at("enderDest")), BODY);
    }
}

fn local_time(source: &Source, value: &str) -> String {
    let emission = source.info.text("ide/dhEmi");
    let received = source.protocol.text("dhRecbto");
    let is_brasilia_summer = received.ends_with("-02:00");
    let is_western_summer = received.ends_with("-03:00") && received < LAST_SUMMER_TIME_END;
    let is_universal = emission.ends_with('Z') || emission.ends_with("+00:00");
    let zone = match source.info.text("ide/cUF") {
        state if state.is_empty() || !is_universal => emission,
        "31" | "32" | "33" | "35" | "41" | "42" | "43" | "52" | "53" if is_brasilia_summer => received,
        "50" | "51" if is_brasilia_summer || is_western_summer => THREE_HOURS_BEHIND,
        "12" => FIVE_HOURS_BEHIND,
        "11" | "13" | "14" | "50" | "51" => FOUR_HOURS_BEHIND,
        _ => THREE_HOURS_BEHIND,
    };
    format::date_time_in_zone_of(value, zone)
}

fn identification(pen: &mut Pen, source: &Source) {
    let ide = source.info.at("ide");
    let number = format::document_number(ide.text("nNF"));
    let series = format::series(ide.text("serie"));
    let issued = local_time(source, ide.text("dhEmi"));
    let acronym = wording(source).acronym;
    let copy = if is_contingency(source) { "   Via Consumidor" } else { "" };
    pen.rule();
    pen.centered(&format!("{acronym} nº {number}   Série {series}   {issued}{copy}"), BODY);
    if is_authorized(source) {
        let received = local_time(source, source.protocol.text("dhRecbto"));
        let decision = if source.is_denied() { "denegação" } else { "autorização" };
        pen.centered(&format!("Protocolo de {decision}: {}", source.protocol.text("nProt")), BODY);
        pen.centered(&format!("Data de {decision}: {received}"), BODY);
    }
    if is_contingency(source) {
        contingency(pen, source);
    }
}
