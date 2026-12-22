use super::{MISSING_EPEC, Source, address_block, phone_of, street_line, tax_id_of};
use crate::access_key::{self, AccessKey};
use crate::canvas::{Canvas, Document, LABEL, PADDING, STROKE};
use crate::flow::{Column, Field, Flow, Row, Setup};
use crate::format::{self, money, quantity};
use crate::geometry::{A4, Rect};
use crate::text::{Align, Fonts, Style};
use crate::xml::Element;

const CONTENT: Rect = Rect::new(5.0, 5.0, 200.0, 287.0);
const FIELD_HEIGHT: f32 = 7.3;
const SECTION_HEIGHT: f32 = 4.2;
const STATEMENT_HEIGHT: f32 = 6.5;
const STUB_HEIGHT: f32 = 15.0;
const STUB_GAP: f32 = 4.0;
const HEADER_COLUMNS: [f32; 3] = [51.0, 30.0, 119.0];
const IDENTITY_HEIGHT: f32 = 39.2;
const IDENTITY_MARGIN: f32 = 2.0;
const BARCODE_HEIGHT: f32 = 11.0;
const TAX_AUTHORITY_WIDTH: f32 = 75.0;
const NOTES_HEIGHT: f32 = 28.0;
const STAMP_HEIGHT: f32 = 40.0;
const FORM_FOOTER_HEIGHT: f32 = 10.0;
const KEY_MARGIN: f32 = 4.4;
const CONTINGENCY_MARGIN: f32 = 4.9;
const LONGEST_INLINE_TAX: usize = 8;

const VALUE: Style = Style::regular(10.0);
const VALUE_BOLD: Style = Style::bold(10.0);
const CAPTION: Style = Style::regular(8.0);
const NOTICE: Style = Style::bold(8.0);
const ISSUER_NAME: Style = Style::bold(12.0);
const ISSUER_DETAILS: Style = Style::bold(8.0);

const PRODUCT_COLUMNS: [Column; 9] = [
    Column::text("CÓDIGO", 16.0),
    Column::text("DESCRIÇÃO DO PRODUTO / SERVIÇO", 41.5),
    Column::number("CST / CFOP", 15.0),
    Column::number("QTD / UN", 15.5),
    Column::number("VLR UNIT", 20.0),
    Column::number("VLR TOTAL", 17.0),
    Column::number("BASES DE CÁLCULO", 27.0),
    Column::number("ALÍQUOTAS", 25.0),
    Column::number("VALOR DOS TRIBUTOS", 27.0),
];

pub fn render(source: &Source, fonts: &Fonts) -> Document {
    let info = source.info;
    let identity_height = identity_height(fonts, info.at("emit"));
    let operation_width = HEADER_COLUMNS[0] + HEADER_COLUMNS[1];
    let operation_height =
        Canvas::labeled_height(fonts, info.text("ide/natOp"), operation_width, VALUE).max(FIELD_HEIGHT);
    let security_paper = on_security_paper(info);
    let content = if security_paper {
        Rect { height: A4.height - STAMP_HEIGHT - FORM_FOOTER_HEIGHT - CONTENT.y, ..CONTENT }
    } else {
        CONTENT
    };
    let setup = Setup {
        paper: A4,
        content,
        header_height: identity_height + operation_height + FIELD_HEIGHT,
        first_page_extra: STUB_HEIGHT + STUB_GAP,
        field_height: FIELD_HEIGHT,
        value_points: VALUE.points,
        body_points: 6.0,
    };
    let mut flow = Flow::new(fonts, setup);
    flow.fields(&[
        Field::new("CÓDIGO DO REGIME TRIBUTÁRIO", tax_regime(info.text("emit/CRT")), 134.0),
        Field::new(
            "TIPO DE REGIME DE APURAÇÃO DO IBS E DA CBS",
            assessment_regime(info.text("emit/tpRegimeIBSCBS")),
            70.0,
        ),
    ]);
    recipient(&mut flow, info);
    location(&mut flow, "Informações do local de retirada", info.at("retirada"));
    location(&mut flow, "Informações do local de entrega", info.at("entrega"));
    billing(&mut flow, info.at("cobr"));
    totals(&mut flow, info.at("total"));
    services(&mut flow, info);
    transport(&mut flow, info.at("transp"));

    let notes = additional_information(source);
    let reserved = (!security_paper).then_some(("RESERVADO AO FISCO", TAX_AUTHORITY_WIDTH));
    let notes_width = CONTENT.width - reserved.map_or(0.0, |(_, width)| width);
    let notes_height = flow.text_box_height(&notes, notes_width, NOTES_HEIGHT);
    flow.section("Dados dos produtos / serviços");
    let products = info.all("det").map(product).collect();
    flow.stretched_table(&PRODUCT_COLUMNS, products, SECTION_HEIGHT + notes_height);
    flow.section("Dados adicionais");
    flow.text_box_beside("INFORMAÇÕES COMPLEMENTARES", &notes, NOTES_HEIGHT, reserved);

    let title = format!("NF-e {}", format::document_number(info.text("ide/nNF")));
    flow.finish(title, |canvas, page, total| {
        let mut area = CONTENT;
        if page == 1 {
            stub(canvas, area.take_top(STUB_HEIGHT), info);
            let gap = area.take_top(STUB_GAP);
            canvas.dashed(gap.x, gap.y + gap.height / 2.0, gap.width - STROKE / 2.0);
        }
        let folio = format!("FOLHA {page:02}/{total:02}");
        let identity = area.take_top(identity_height + operation_height);
        header(canvas, identity, operation_height, source, &folio);
        registrations(canvas, area.take_top(FIELD_HEIGHT), info.at("emit"));
    })
}

fn stub(canvas: &mut Canvas, area: Rect, info: Element) {
    let [mut receipt, number] = area.columns(&[160.0, 44.0])[..] else { return };
    let statement = receipt.take_top(STATEMENT_HEIGHT);
    canvas.frame(statement);
    let text = format!(
        "RECEBEMOS DE {} OS PRODUTOS / SERVIÇOS CONSTANTES DA NOTA FISCAL ELETRÔNICA INDICADA AO LADO",
        info.text("emit/xNome").to_uppercase()
    );
    canvas.paragraph(statement.inset(PADDING, PADDING), &text, LABEL, Align::Left);
    let signature = receipt.columns(&[41.0, 119.0]);
    canvas.labeled(signature[0], "DATA DE RECEBIMENTO", "", Align::Left, VALUE);
    canvas.labeled(signature[1], "IDENTIFICAÇÃO E ASSINATURA DO RECEBEDOR", "", Align::Left, VALUE);

    canvas.frame(number);
    let mut lines = number.inset(PADDING, PADDING);
    let height = lines.height / 3.0;
    for text in ["NF-e", &number_line(info), &series_line(info)] {
        canvas.line(lines.take_top(height), text, VALUE_BOLD, Align::Center);
    }
}

fn header(canvas: &mut Canvas, area: Rect, operation_height: f32, source: &Source, folio: &str) {
    let info = source.info;
    let height = area.height - operation_height;
    let [issuer, danfe, mut right] = area.columns(&HEADER_COLUMNS)[..] else { return };
    issuer_box(canvas, Rect { height, ..issuer }, info.at("emit"));
    danfe_box(canvas, Rect { height, ..danfe }, info, folio);
    let operation = Rect::new(area.x, area.y + height, right.x - area.x, operation_height);
    canvas.labeled(operation, "NATUREZA DA OPERAÇÃO", info.text("ide/natOp"), Align::Left, VALUE);

    let barcode = right.take_top(BARCODE_HEIGHT);
    canvas.frame(barcode);
    if let Some(key) = source.key() {
        canvas.barcode(barcode.inset(KEY_MARGIN, 1.0), key.as_str());
    }
    canvas.labeled(right.take_top(FIELD_HEIGHT), "CHAVE DE ACESSO", &source.key_text(), Align::Center, VALUE_BOLD);

    let mut verification = right.take_top(right.height - operation_height);
    canvas.frame(verification);
    let notices = notices(source).join("\n");
    if on_security_paper(info) {
        let notices_area = verification.take_top(verification.height - BARCODE_HEIGHT);
        canvas.paragraph(notices_area.inset(1.0, 0.4), &notices, NOTICE, Align::Center);
        let code = contingency_code(info);
        if let Some(code) = &code {
            canvas.barcode(verification.inset(CONTINGENCY_MARGIN, 1.0), code);
        }
        let grouped = code.map(|code| in_fours(&code)).unwrap_or_default();
        canvas.labeled(right, "DADOS DA NF-E", &grouped, Align::Center, VALUE);
    } else {
        let mut inner = verification.inset(1.0, 0.8);
        let query = authenticity_query(info);
        let query_height = canvas.fonts.paragraph(query, VALUE, inner.width, Align::Center).height;
        let notices_height = if notices.is_empty() { 0.0 } else { inner.height - query_height };
        canvas.paragraph(inner.take_top(notices_height), &notices, NOTICE, Align::Center);
        canvas.paragraph(inner, query, VALUE, Align::Center);
        let (label, protocol) = protocol(source);
        canvas.labeled(right, label, &protocol, Align::Center, VALUE);
    }
}

fn registrations(canvas: &mut Canvas, area: Rect, issuer: Element) {
    let areas = area.columns(&[1.0, 1.0, 1.0]);
    canvas.labeled(areas[0], "INSCRIÇÃO ESTADUAL", issuer.text("IE"), Align::Left, VALUE);
    let label = "INSCRIÇÃO ESTADUAL DO SUBSTITUTO TRIBUTÁRIO";
    canvas.labeled(areas[1], label, issuer.text("IEST"), Align::Left, VALUE);
    canvas.labeled(areas[2], "CNPJ / CPF", &tax_id_of(issuer), Align::Left, VALUE);
}

fn identity_height(fonts: &Fonts, issuer: Element) -> f32 {
    let width = HEADER_COLUMNS[0] - 2.0 * IDENTITY_MARGIN;
    let name = fonts.paragraph(issuer.text("xNome"), ISSUER_NAME, width, Align::Center).height;
    let details = fonts.paragraph(&address_block(issuer.at("enderEmit")), ISSUER_DETAILS, width, Align::Center).height;
    (name + details + 3.0 * IDENTITY_MARGIN).max(IDENTITY_HEIGHT)
}

fn issuer_box(canvas: &mut Canvas, area: Rect, issuer: Element) {
    canvas.frame(area);
    let mut inner = area.inset(IDENTITY_MARGIN, IDENTITY_MARGIN);
    let name = issuer.text("xNome");
    let details = address_block(issuer.at("enderEmit"));
    let name_height = canvas.fonts.paragraph(name, ISSUER_NAME, inner.width, Align::Center).height;
    let details_height = canvas.fonts.paragraph(&details, ISSUER_DETAILS, inner.width, Align::Center).height;
    inner.take_top((inner.height - name_height - IDENTITY_MARGIN - details_height) / 2.0);
    canvas.top_paragraph(inner.take_top(name_height + IDENTITY_MARGIN), name, ISSUER_NAME, Align::Center);
    canvas.top_paragraph(inner, &details, ISSUER_DETAILS, Align::Center);
}

fn danfe_box(canvas: &mut Canvas, area: Rect, info: Element, folio: &str) {
    canvas.frame(area);
    let mut inner = area.inset(0.5, 0.5);
    canvas.line(inner.take_top(5.0), "DANFE", ISSUER_NAME, Align::Center);
    let subtitle = "DOCUMENTO\nAUXILIAR DA NOTA\nFISCAL ELETRÔNICA";
    canvas.paragraph(inner.take_top(10.5), subtitle, CAPTION, Align::Center);
    inner.take_top(1.0);

    let direction = inner.take_top(7.0).inset(1.0, 0.0);
    canvas.paragraph(direction, "0 - ENTRADA\n1 - SAÍDA", CAPTION, Align::Left);
    let mark = Rect::new(direction.right() - 5.5, direction.y + 1.0, 5.0, 5.0);
    canvas.frame(mark);
    canvas.line(mark, info.text("ide/tpNF"), VALUE_BOLD, Align::Center);
    inner.take_top(0.5);

    let height = inner.height / 3.0;
    for text in [&number_line(info), &series_line(info), folio] {
        canvas.line(inner.take_top(height), text, VALUE_BOLD, Align::Center);
    }
}

fn authenticity_query(info: Element) -> &'static str {
    match info.text("ide/tpEmis") {
        "4" => "Consulta de autenticidade no portal da NF-e\nwww.nfe.fazenda.gov.br/portal",
        _ => {
            "Consulta de autenticidade no portal nacional da NF-e\n\
             www.nfe.fazenda.gov.br/portal ou no site da Sefaz Autorizadora"
        }
    }
}

fn protocol(source: &Source) -> (&'static str, String) {
    let protocol = source.protocol_text();
    match source.info.text("ide/tpEmis") {
        _ if source.is_denied() => ("PROTOCOLO DE DENEGAÇÃO DE USO", protocol),
        "4" if protocol.is_empty() => ("PROTOCOLO DE AUTORIZAÇÃO DO EPEC", MISSING_EPEC.to_owned()),
        _ => ("PROTOCOLO DE AUTORIZAÇÃO DE USO", protocol),
    }
}

fn notices(source: &Source) -> Vec<String> {
    let contingency = match source.info.text("ide/tpEmis") {
        "2" | "5" => Some("DANFE EM CONTINGÊNCIA - IMPRESSO EM DECORRÊNCIA DE PROBLEMAS TÉCNICOS"),
        "4" => Some(
            "DANFE IMPRESSO EM CONTINGÊNCIA - EPEC REGULARMENTE RECEBIDO PELA \
             SECRETARIA DA RECEITA FEDERAL DO BRASIL",
        ),
        "9" if !source.protocol.exists() => Some("EMITIDA EM CONTINGÊNCIA - PENDENTE DE AUTORIZAÇÃO"),
        _ => None,
    };
    source.notice().into_iter().chain(contingency.map(str::to_owned)).collect()
}

fn on_security_paper(info: Element) -> bool {
    matches!(info.text("ide/tpEmis"), "2" | "5")
}

fn contingency_code(info: Element) -> Option<String> {
    let recipient = info.at("dest");
    let highlighted = |path| if format::is_zero(info.text(path)) { '2' } else { '1' };
    let cents: String = money(info.text("total/ICMSTot/vNF")).chars().filter(char::is_ascii_digit).collect();
    let body = format!(
        "{}{}{:0>14}{cents:0>14}{}{}{}",
        recipient.text("enderDest/cMun").get(..2)?,
        info.text("ide/tpEmis"),
        recipient.first_text(&["CNPJ", "CPF"]),
        highlighted("total/ICMSTot/vICMS"),
        highlighted("total/ICMSTot/vST"),
        issue_date(info).get(8..10)?,
    );
    let valid = body.len() == 35 && body.bytes().all(|b| b.is_ascii_digit() || b.is_ascii_uppercase());
    valid.then(|| format!("{body}{}", access_key::check_digit(&body)))
}

fn issue_date<'a>(info: Element<'a>) -> &'a str {
    info.first_text(&["ide/dhEmi", "ide/dEmi"])
}

fn in_fours(code: &str) -> String {
    let groups: Vec<_> = code.as_bytes().chunks(4).map(String::from_utf8_lossy).collect();
    groups.join(" ")
}

fn number_line(info: Element) -> String {
    format!("Nº {}", format::document_number(info.text("ide/nNF")))
}

fn series_line(info: Element) -> String {
    format!("SÉRIE {}", format::series(info.text("ide/serie")))
}

fn tax_regime(code: &str) -> &str {
    match code {
        "1" => "1 - SIMPLES NACIONAL",
        "2" => "2 - SIMPLES NACIONAL, EXCESSO SUBLIMITE DE RECEITA BRUTA",
        "3" => "3 - REGIME NORMAL",
        "4" => "4 - MICROEMPREENDEDOR INDIVIDUAL - MEI",
        other => other,
    }
}

fn assessment_regime(code: &str) -> &str {
    match code {
        "1" => "1 - REGIME REGULAR",
        "2" => "2 - OPÇÃO PENDENTE, CRT 1",
        "3" => "3 - OPÇÃO PENDENTE, CRT 2",
        "4" => "4 - OPÇÃO PENDENTE, REG. REGULAR",
        other => other,
    }
}

fn recipient(flow: &mut Flow, info: Element) {
    let person = info.at("dest");
    let departure = info.first_text(&["ide/dhSaiEnt", "ide/dSaiEnt"]);
    let departure_time = match &*format::time(departure) {
        "" => info.text("ide/hSaiEnt").to_owned(),
        time => time.to_owned(),
    };
    let [mut street, mut city] = address_rows(person.at("enderDest"), person.text("IE"));
    street.push(Field::new("DATA DE ENTRADA / SAÍDA", format::date(departure), 33.0).bold());
    city.push(Field::new("HORA DE SAÍDA", departure_time, 33.0).bold());
    flow.section("Destinatário / Remetente");
    flow.fields(&[
        Field::new("NOME / RAZÃO SOCIAL", person.text("xNome"), 130.0),
        Field::new("CNPJ / CPF", tax_id_of(person), 41.0).bold(),
        Field::new("DATA DE EMISSÃO", format::date(issue_date(info)), 33.0),
    ]);
    flow.fields(&street);
    flow.fields(&city);
}

fn location(flow: &mut Flow, title: &str, place: Element) {
    if place.exists() {
        flow.section(title);
        flow.fields(&[
            Field::new("NOME / RAZÃO SOCIAL", place.text("xNome"), 130.0),
            Field::new("CNPJ / CPF", tax_id_of(place), 41.0).bold(),
        ]);
        for row in address_rows(place, place.text("IE")) {
            flow.fields(&row);
        }
    }
}

fn address_rows(address: Element, state_registration: &str) -> [Vec<Field<'static>>; 2] {
    let country = if address.text("UF") == "EX" { address.text("xPais") } else { "" };
    [
        vec![
            Field::new("ENDEREÇO", street_line(address), 101.0),
            Field::new("BAIRRO / DISTRITO", address.text("xBairro"), 49.0),
            Field::new("CEP", format::postal_code(address.text("CEP")), 21.0),
        ],
        vec![
            Field::new("MUNICÍPIO", format::join([address.text("xMun"), country], " - "), 82.0),
            Field::new("FONE / FAX", phone_of(address, address.text("fone")), 38.0),
            Field::new("UF", address.text("UF"), 10.0).center(),
            Field::new("INSCRIÇÃO ESTADUAL", state_registration, 41.0),
        ],
    ]
}

fn billing(flow: &mut Flow, billing: Element) {
    flow.section("Fatura / Duplicatas");
    let invoice = billing.at("fat");
    if invoice.exists() {
        flow.fields(&[
            Field::new("NÚMERO DA FATURA", invoice.text("nFat"), 1.0),
            Field::new("VALOR ORIGINAL", money(invoice.text("vOrig")), 1.0).right(),
            Field::new("VALOR DO DESCONTO", money(invoice.text("vDesc")), 1.0).right(),
            Field::new("VALOR LÍQUIDO", money(invoice.text("vLiq")), 1.0).right(),
        ]);
    }
    let installments = billing.all("dup").map(|installment| {
        let due = format::date(installment.text("dVenc"));
        let value = money(installment.text("vDup"));
        let content = format::join([installment.text("nDup"), &due, &value], "  ");
        Field::new("DUPLICATA / VENCIMENTO / VALOR", content, 1.0)
    });
    flow.grid(installments, 3);
}

fn totals(flow: &mut Flow, total: Element) {
    let amount = |label, path, weight| Field::new(label, money(total.text(path)), weight).right();
    flow.section("Total dos produtos e total da nota");
    let grand_total = money(total.first_text(&["vNFTot", "ICMSTot/vNF"]));
    flow.fields(&[
        amount("VALOR TOTAL DOS PRODUTOS", "ICMSTot/vProd", 38.0),
        amount("VALOR DO FRETE", "ICMSTot/vFrete", 32.0),
        amount("VALOR DO SEGURO", "ICMSTot/vSeg", 32.0),
        amount("DESCONTO", "ICMSTot/vDesc", 32.0),
        amount("OUTRAS DESPESAS", "ICMSTot/vOutro", 32.0),
        Field::new("VALOR TOTAL DA NOTA", grand_total, 38.0).right().bold(),
    ]);

    flow.section("Total do ICMS / IPI");
    flow.fields(&[
        amount("BASE DE CÁLCULO DO ICMS", "ICMSTot/vBC", 1.0),
        amount("VALOR DO ICMS", "ICMSTot/vICMS", 1.0),
        amount("BASE DE CÁLCULO DO ICMS ST", "ICMSTot/vBCST", 1.0),
        amount("VALOR DO ICMS ST", "ICMSTot/vST", 1.0),
        amount("VALOR DO IPI", "ICMSTot/vIPI", 1.0),
    ]);
    conditional_totals(
        flow,
        total,
        &[
            ("VALOR DO FCP", "ICMSTot/vFCP"),
            ("VALOR DO FCP RETIDO POR ST", "ICMSTot/vFCPST"),
            ("VALOR DO DIFAL NA UF DE DESTINO", "ICMSTot/vICMSUFDest"),
            ("VALOR DO FCP NA UF DE DESTINO", "ICMSTot/vFCPUFDest"),
            ("BC DO ICMS MONOFÁSICO", "ICMSTot/qBCMono"),
            ("VALOR DO ICMS MONOFÁSICO", "ICMSTot/vICMSMono"),
            ("BC DO ICMS MONOFÁSICO POR RETENÇÃO", "ICMSTot/qBCMonoReten"),
            ("VALOR DO ICMS MONOFÁSICO POR RETENÇÃO", "ICMSTot/vICMSMonoReten"),
            ("VALOR DO IPI DEVOLVIDO", "ICMSTot/vIPIDevol"),
            ("VALOR DO IMPOSTO DE IMPORTAÇÃO", "ICMSTot/vII"),
            ("VALOR DO ICMS DESONERADO", "ICMSTot/vICMSDeson"),
        ],
    );

    if total.first_of(&["IBSCBSTot", "ISTot"]).exists() {
        flow.section("Total do IBS / CBS / IS");
        flow.fields(&[
            amount("VALOR DA CBS", "IBSCBSTot/gCBS/vCBS", 1.0),
            amount("VALOR DO IBS UF", "IBSCBSTot/gIBS/gIBSUF/vIBSUF", 1.0),
            amount("VALOR DO IBS MUNICÍPIO", "IBSCBSTot/gIBS/gIBSMun/vIBSMun", 1.0),
            amount("VALOR DO IMPOSTO SELETIVO", "ISTot/vIS", 1.0),
        ]);
        conditional_totals(
            flow,
            total,
            &[
                ("VALOR DO IBS MONOFÁSICO", "IBSCBSTot/gMono/vIBSMono"),
                ("VALOR DA CBS MONOFÁSICA", "IBSCBSTot/gMono/vCBSMono"),
                ("VALOR DO IBS MONOFÁSICO POR RETENÇÃO", "IBSCBSTot/gMono/vIBSMonoReten"),
                ("VALOR DA CBS MONOFÁSICA POR RETENÇÃO", "IBSCBSTot/gMono/vCBSMonoReten"),
                ("IBS MONOFÁSICO RETIDO ANTERIORMENTE", "IBSCBSTot/gMono/vIBSMonoRet"),
                ("CBS MONOFÁSICA RETIDA ANTERIORMENTE", "IBSCBSTot/gMono/vCBSMonoRet"),
                ("VALOR DO IBS DO SIMPLES NACIONAL", "IBSCBSTot/gTribSN/vIBSSN"),
                ("VALOR DA CBS DO SIMPLES NACIONAL", "IBSCBSTot/gTribSN/vCBSSN"),
            ],
        );
    }
}

fn conditional_totals(flow: &mut Flow, total: Element, candidates: &[(&str, &str)]) {
    let fields: Vec<Field> = candidates
        .iter()
        .filter(|(_, path)| !format::is_zero(total.text(path)))
        .map(|(label, path)| Field::new(label, money(total.text(path)), 1.0).right())
        .collect();
    for row in fields.chunks(4) {
        flow.fields(row);
    }
}

fn services(flow: &mut Flow, info: Element) {
    let services = info.at("total/ISSQNtot");
    if services.exists() {
        flow.section("Cálculo do ISSQN");
        flow.fields(&[
            Field::new("INSCRIÇÃO MUNICIPAL", info.text("emit/IM"), 1.0),
            Field::new("VALOR TOTAL DOS SERVIÇOS", money(services.text("vServ")), 1.0).right(),
            Field::new("BASE DE CÁLCULO DO ISSQN", money(services.text("vBC")), 1.0).right(),
            Field::new("VALOR DO ISSQN", money(services.text("vISS")), 1.0).right(),
        ]);
    }
}

fn transport(flow: &mut Flow, transport: Element) {
    let carrier = transport.at("transporta");
    let vehicle = transport.at("veicTransp");
    flow.section("Transportador / Volumes transportados");
    flow.fields(&[
        Field::new("NOME / RAZÃO SOCIAL", carrier.text("xNome"), 77.0),
        Field::new("FRETE POR CONTA", freight(transport.text("modFrete")), 38.0),
        Field::new("CÓDIGO ANTT", vehicle.text("RNTC"), 19.0),
        Field::new("PLACA DO VEÍCULO", vehicle.text("placa"), 25.0),
        Field::new("UF", vehicle.text("UF"), 8.0).center(),
        Field::new("CNPJ / CPF", tax_id_of(carrier), 37.0),
    ]);
    if carrier.exists() {
        flow.fields(&[
            Field::new("ENDEREÇO", carrier.text("xEnder"), 97.0),
            Field::new("MUNICÍPIO", carrier.text("xMun"), 62.0),
            Field::new("UF", carrier.text("UF"), 8.0).center(),
            Field::new("INSCRIÇÃO ESTADUAL", carrier.text("IE"), 37.0),
        ]);
    }
    for volume in transport.all("vol") {
        flow.fields(&[
            Field::new("QUANTIDADE", quantity(volume.text("qVol")), 29.0).right(),
            Field::new("ESPÉCIE", volume.text("esp"), 34.0),
            Field::new("MARCA", volume.text("marca"), 34.0),
            Field::new("NUMERAÇÃO", volume.text("nVol"), 43.0),
            Field::new("PESO BRUTO", quantity(volume.text("pesoB")), 32.0).right(),
            Field::new("PESO LÍQUIDO", quantity(volume.text("pesoL")), 32.0).right(),
        ]);
    }
}

fn freight(mode: &str) -> &str {
    match mode {
        "0" => "0 - Remetente",
        "1" => "1 - Destinatário",
        "2" => "2 - Terceiros",
        "3" => "3 - Próprio/Remetente",
        "4" => "4 - Próprio/Destinatário",
        "9" => "9 - Sem Transporte",
        other => other,
    }
}

fn product(item: Element) -> Row {
    let product = item.at("prod");
    let icms = icms_of(item);
    let situation = match icms.text("CSOSN") {
        "" => named("CST", &format!("{}{}", icms.text("orig"), icms.text("CST"))),
        code => named("CSOSN", &format!("{}{code}", icms.text("orig"))),
    };
    let taxes = item_taxes(item);
    let stacked = |column: usize| taxes.iter().map(|tax| &*tax[column]).collect::<Vec<_>>().join("\n");
    Row {
        cells: vec![
            product.text("cProd").to_owned(),
            description(item),
            format::join([&*situation, &named("CFOP", product.text("CFOP"))], "\n"),
            format::join([&*quantity(product.text("qCom")), product.text("uCom")], "\n"),
            format::unit_price(product.text("vUnCom")),
            money(product.text("vProd")),
            stacked(0),
            stacked(1),
            stacked(2),
        ],
        note: item.text("infAdProd").to_owned(),
    }
}

fn description(item: Element) -> String {
    let product = item.at("prod");
    let taxable_price = product.text("vUnTrib");
    let taxable = if format::unit_price(taxable_price) == format::unit_price(product.text("vUnCom")) {
        String::new()
    } else {
        per_unit(taxable_price, product.text("uTrib"))
    };
    let tags = [
        named("NCM", product.text("NCM")),
        named("cClassTrib", item.text("imposto/IBSCBS/cClassTrib")),
        named("VLR UNIT TRIBUTÁVEL", &taxable),
    ];
    let tags: Vec<String> = tags.iter().filter(|tag| !tag.is_empty()).map(|tag| format!("[{tag}]")).collect();
    format::join([product.text("xProd"), &tags.join(" ")], "\n")
}

fn icms_of<'a>(item: Element<'a>) -> Element<'a> {
    let icms = item.at("imposto/ICMS");
    icms.children().next().unwrap_or(icms)
}

type TaxLine = [String; 3];

fn item_taxes(item: Element) -> Vec<TaxLine> {
    let unit = item.text("prod/uTrib");
    let icms = icms_of(item);
    let mut lines = vec![
        ad_valorem("ICMS", icms, ["vBC", "pICMS", "vICMS"]),
        ad_rem("ICMS MONO", icms, ["qBCMono", "adRemICMS", "vICMSMono"], unit),
        ad_rem("ICMS MONO RET", icms, ["qBCMonoReten", "adRemICMSReten", "vICMSMonoReten"], unit),
        ad_rem("ICMS MONO RET ANT", icms, ["qBCMonoRet", "adRemICMSRet", "vICMSMonoRet"], unit),
    ];
    let consumption = item.at("imposto/IBSCBS");
    lines.extend(regular(consumption.at("gIBSCBS")));
    let simplified = consumption.at("gTribSN");
    lines.push(ad_valorem("IBS SN", simplified.at("gIBSSN"), ["vBC", "pIBSSN", "vIBSSN"]));
    lines.push(ad_valorem("CBS SN", simplified.at("gCBSSN"), ["vBC", "pCBSSN", "vCBSSN"]));
    lines.extend(monophase(consumption.at("gIBSCBSMono"), unit));
    let ipi = item.at("imposto/IPI/IPITrib");
    lines.push(ad_valorem("IPI", ipi, ["vBC", "pIPI", "vIPI"]));
    lines.push(ad_rem("IPI", ipi, ["qUnid", "vUnid", "vIPI"], unit));
    lines.extend(selective(item.first_of(&["imposto/IS/gIS", "imposto/IS"])));
    lines.retain(|line| line.iter().any(|cell| !cell.is_empty()));
    lines
}

fn regular(group: Element) -> [TaxLine; 3] {
    let line = |name, base, share: Element, nominal, value| {
        let rate = percent(share.first_text(&["gRed/pAliqEfet", nominal]));
        [base, named(name, &rate), named(name, &money(share.text(value)))]
    };
    let base = named("IBS/CBS", &money(group.text("vBC")));
    [
        line("IBS UF", base, group.at("gIBSUF"), "pIBSUF", "vIBSUF"),
        line("IBS MUN", String::new(), group.at("gIBSMun"), "pIBSMun", "vIBSMun"),
        line("CBS", String::new(), group.at("gCBS"), "pCBS", "vCBS"),
    ]
}

fn monophase(group: Element, unit: &str) -> [TaxLine; 13] {
    let ibs = group.first_of(&["gIBSMonoAdRem", "gIBSMonoAdValorem"]);
    let ibs = if ibs.exists() { ibs } else { group };
    let cbs = group.first_of(&["gCBSMonoAdRem", "gCBSMonoAdValorem"]);
    let cbs = if cbs.exists() { cbs } else { group };
    let [ibs_due, ibs_retained] = [ibs.at("gMonoPadrao"), ibs.at("gMonoReten")];
    let [cbs_due, cbs_retained] = [cbs.at("gMonoPadrao"), cbs.at("gMonoReten")];
    let retained_earlier = |name, tax: Element, rate, value| {
        let base = with_unit(&quantity(tax.text("qBCMonoRet")), " ", unit);
        stated_tax(name, [base, per_unit(tax.text(rate), unit), money(tax.text(value))])
    };
    let biofuel_difference = |name, tax: Element, value| {
        let base = with_unit(&quantity(tax.text("qBCBioComb")), " ", unit);
        stated_tax(name, [base, String::new(), money(tax.text(value))])
    };
    [
        ad_rem("IBS MONO", ibs_due, ["qBCMono", "adRemIBS", "vIBSMono"], unit),
        ad_valorem("IBS UF MONO", ibs_due, ["vBCMono", "pAliqMonoUF", "vIBSMonoUF"]),
        ad_valorem("IBS MUN MONO", ibs_due, ["vBCMono", "pAliqMonoMun", "vIBSMonoMun"]),
        ad_rem("IBS MONO RET", ibs_retained, ["qBCMonoReten", "adRemIBSReten", "vIBSMonoReten"], unit),
        ad_valorem("IBS MONO RET", ibs_retained, ["vBCMonoReten", "pAliqMonoReten", "vIBSMonoReten"]),
        retained_earlier("IBS MONO RET ANT", ibs.at("gMonoRet"), "adRemIBSRet", "vIBSMonoRet"),
        biofuel_difference("IBS DIF BIO", ibs.at("gpBioDiferenca"), "vIBSDiferenca"),
        ad_rem("CBS MONO", cbs_due, ["qBCMono", "adRemCBS", "vCBSMono"], unit),
        ad_valorem("CBS MONO", cbs_due, ["vBCMono", "pAliqMonoCBS", "vCBSMono"]),
        ad_rem("CBS MONO RET", cbs_retained, ["qBCMonoReten", "adRemCBSReten", "vCBSMonoReten"], unit),
        ad_valorem("CBS MONO RET", cbs_retained, ["vBCMonoReten", "pAliqMonoReten", "vCBSMonoReten"]),
        retained_earlier("CBS MONO RET ANT", cbs.at("gMonoRet"), "adRemCBSRet", "vCBSMonoRet"),
        biofuel_difference("CBS DIF BIO", cbs.at("gpBioDiferenca"), "vCBSDiferenca"),
    ]
}

fn selective(tax: Element) -> [TaxLine; 3] {
    let mut specific = TaxLine::default();
    let mut proportional = ad_valorem("IS", tax, ["vBCIS", "pIS", "vIS"]);
    let rate = if tax.text("adRemIS").is_empty() { "pISEspec" } else { "adRemIS" };
    if !format::is_zero(tax.text(rate)) {
        specific = ad_rem("IS", tax, ["qTrib", rate, "vIS"], tax.text("uTrib"));
        if format::is_zero(tax.text("pIS")) {
            proportional = TaxLine::default();
        } else {
            specific[2].clear();
        }
    }
    let effective = named("IS EFETIVA", &percent(tax.text("gRed/pAliqEfetIS")));
    [proportional, [String::new(), effective, String::new()], specific]
}

fn ad_valorem(name: &str, tax: Element, [base, rate, value]: [&str; 3]) -> TaxLine {
    tax_line(name, money(tax.text(base)), percent(tax.text(rate)), tax.text(value))
}

fn ad_rem(name: &str, tax: Element, [base, rate, value]: [&str; 3], unit: &str) -> TaxLine {
    tax_line(name, with_unit(&quantity(tax.text(base)), " ", unit), per_unit(tax.text(rate), unit), tax.text(value))
}

fn tax_line(name: &str, base: String, rate: String, value: &str) -> TaxLine {
    if base.is_empty() && rate.is_empty() {
        return TaxLine::default();
    }
    stated_tax(name, [base, rate, money(value)])
}

fn stated_tax(name: &str, amounts: TaxLine) -> TaxLine {
    if amounts.iter().all(String::is_empty) {
        return amounts;
    }
    let separator = if name.len() > LONGEST_INLINE_TAX { "\n" } else { " " };
    amounts.map(|amount| match (amount.is_empty(), separator) {
        (true, "\n") => "\n".to_owned(),
        (true, _) => String::new(),
        _ => format!("{name}{separator}{amount}"),
    })
}

fn percent(value: &str) -> String {
    if value.is_empty() { String::new() } else { format!("{}%", format::percent(value)) }
}

fn per_unit(value: &str, unit: &str) -> String {
    with_unit(&format::unit_price(value), "/", unit)
}

fn with_unit(amount: &str, separator: &str, unit: &str) -> String {
    if amount.is_empty() { String::new() } else { format::join([amount, unit], separator) }
}

fn named(name: &str, value: &str) -> String {
    if value.is_empty() { String::new() } else { format!("{name} {value}") }
}

fn additional_information(source: &Source) -> String {
    let info = source.info;
    let protocol = if on_security_paper(info) { source.protocol_text() } else { String::new() };
    let subject = if source.is_denied() { "denegação" } else { "autorização" };
    let protocol = named(&format!("Protocolo de {subject} de uso:"), &protocol);
    let started = named("Início da contingência:", &format::date_time(info.text("ide/dhCont")));
    let reason = named("Motivo:", info.text("ide/xJust"));
    let notices = notices(source);
    let stated = [info.text("infAdic/infAdFisco"), info.text("infAdic/infCpl")];
    let unstated = unstated_details(info, &stated.join("\n"));
    let notes = [&*started, &reason, &protocol].into_iter().chain(stated).chain([&*unstated]);
    format::join(notices.iter().map(String::as_str).chain(notes), "\n")
}

fn unstated_details(info: Element, stated: &str) -> String {
    let stated_words = words(stated);
    let stated_characters = stated_words.concat();
    let references: Vec<String> = info
        .at("ide")
        .all("NFref")
        .flat_map(|group| group.children())
        .map(reference)
        .filter(|reference| !stated_characters.contains(&words(reference).concat()))
        .collect();
    let export = info.at("exporta");
    let boarding = [export.first_text(&["xLocExporta", "xLocEmbarq"]), export.first_text(&["UFSaidaPais", "UFEmbarq"])];
    let purchase = info.at("compra");
    let details = [
        named("Documentos referenciados:", &references.join("; ")),
        named("Local de embarque:", &format::join(boarding, " - ")),
        named("Local de despacho:", export.text("xLocDespacho")),
        named("Nota de empenho:", purchase.text("xNEmp")),
        named("Pedido:", purchase.text("xPed")),
        named("Contrato:", purchase.text("xCont")),
    ];
    let details = details.into_iter().chain(tax_office(info.at("avulsa"))).filter(|detail| {
        let detail = words(detail);
        !detail.is_empty() && !stated_words.windows(detail.len()).any(|window| window == detail)
    });
    details.collect::<Vec<_>>().join("\n")
}

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).map(str::to_lowercase).collect()
}

fn reference(document: Element) -> String {
    let key = document.value();
    if !key.is_empty() {
        return AccessKey::parse(key).map_or_else(|| key.to_owned(), |key| key.grouped().replace(' ', "\u{a0}"));
    }
    let parts = [
        named("modelo", document.text("mod")),
        named("série", document.text("serie")),
        named("nº", document.text("nNF")),
        named("ECF", document.text("nECF")),
        named("COO", document.text("nCOO")),
        named("emissão (AAMM)", document.text("AAMM")),
        named("CNPJ / CPF", &tax_id_of(document)),
    ];
    format::join(parts.iter().map(String::as_str), " ")
}

fn tax_office(office: Element) -> [String; 3] {
    let line = |name, parts: &[String]| named(name, &format::join(parts.iter().map(String::as_str), " - "));
    let text = |path| office.text(path).to_owned();
    [
        line(
            "NF-e avulsa emitida por:",
            &[
                text("xOrgao"),
                text("repEmi"),
                text("UF"),
                named("CNPJ", &format::tax_id(office.text("CNPJ"))),
                named("Fone:", &format::phone(office.text("fone"))),
            ],
        ),
        line("Agente:", &[text("xAgente"), named("matrícula", office.text("matr"))]),
        line(
            "DAR:",
            &[
                text("nDAR"),
                named("emissão", &format::date(office.text("dEmi"))),
                named("valor", &money(office.text("vDAR"))),
                named("pagamento", &format::date(office.text("dPag"))),
            ],
        ),
    ]
}
