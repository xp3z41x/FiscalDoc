use super::transport::{self, Header, SETUP};
use super::{Source, city_line, phone_of, street_line, tax_id_of};
use crate::canvas::Document;
use crate::flow::{Column, Field, Flow, Row};
use crate::format::{self, money};
use crate::text::Fonts;
use crate::xml::Element;

const DOCUMENT_COLUMNS: [Column; 6] = [
    Column::text("TIPO", 30.0),
    Column::code("CNPJ/CPF DO EMITENTE", 30.0),
    Column::code("SÉRIE", 10.0),
    Column::code("NÚMERO", 24.0),
    Column::code("EMISSÃO", 18.0),
    Column::code("CHAVE DE ACESSO", 88.0),
];

const DELIVERY_COLUMNS: [Column; 5] = [
    Column::code("ITEM", 10.0),
    Column::text("ORIGEM DA PRESTAÇÃO", 60.0),
    Column::text("DESTINO DA PRESTAÇÃO", 60.0),
    Column::number("VALOR DA PRESTAÇÃO", 35.0),
    Column::number("VALOR A RECEBER", 35.0),
];

const VEHICLE_COLUMNS: [Column; 5] = [
    Column::code("CHASSI", 50.0),
    Column::text("COR", 50.0),
    Column::code("MARCA / MODELO", 30.0),
    Column::number("VALOR UNITÁRIO", 35.0),
    Column::number("FRETE UNITÁRIO", 35.0),
];

const DANGEROUS_COLUMNS: [Column; 4] = [
    Column::code("NÚMERO ONU", 25.0),
    Column::text("QUANTIDADE TOTAL DE VOLUMES", 50.0),
    Column::number("QUANTIDADE TOTAL DE ARTIGOS", 45.0),
    Column::text("UNIDADE DE MEDIDA", 80.0),
];

const CONTAINER_COLUMNS: [Column; 2] =
    [Column::code("IDENTIFICAÇÃO DO CONTÊINER", 60.0), Column::text("LACRES", 140.0)];

const CONTAINER_DOCUMENT_COLUMNS: [Column; 6] = [
    Column::code("CONTÊINER", 34.0),
    Column::text("TIPO", 14.0),
    Column::code("CNPJ/CPF DO EMITENTE", 30.0),
    Column::code("SÉRIE", 10.0),
    Column::code("NÚMERO", 24.0),
    Column::code("CHAVE DE ACESSO", 88.0),
];

const RAILWAY_COLUMNS: [Column; 4] = [
    Column::code("CÓDIGO INTERNO", 30.0),
    Column::code("CNPJ", 35.0),
    Column::code("INSCRIÇÃO ESTADUAL", 35.0),
    Column::text("RAZÃO SOCIAL", 100.0),
];

const INSURANCE_COLUMNS: [Column; 5] = [
    Column::text("RESPONSÁVEL", 40.0),
    Column::text("SEGURADORA", 60.0),
    Column::code("NÚMERO DA APÓLICE", 35.0),
    Column::code("NÚMERO DA AVERBAÇÃO", 35.0),
    Column::number("VALOR DA CARGA", 30.0),
];

const ROAD_VEHICLE_COLUMNS: [Column; 6] = [
    Column::text("TIPO", 20.0),
    Column::code("PLACA", 25.0),
    Column::code("UF", 10.0),
    Column::code("RENAVAM", 30.0),
    Column::code("RNTRC DO PROPRIETÁRIO", 35.0),
    Column::text("PROPRIETÁRIO", 80.0),
];

const TOLL_COLUMNS: [Column; 4] = [
    Column::code("FORNECEDOR CNPJ", 55.0),
    Column::code("Nº COMPROVANTE", 55.0),
    Column::code("RESPONSÁVEL CNPJ", 55.0),
    Column::number("VALOR", 35.0),
];

pub fn render(source: &Source, fonts: &Fonts) -> Document {
    let info = source.info;
    let simplified = source.document.name() == "CTeSimp";
    let body = if simplified { info } else { info.at("infCTeNorm") };
    let mut flow = Flow::new(fonts, SETUP);
    route(&mut flow, info);
    if !simplified {
        participants(&mut flow, info);
    }
    payer(&mut flow, info);
    cargo(&mut flow, body.at("infCarga"), simplified);
    deliveries(&mut flow, info);
    values(&mut flow, info.first_of(&["vPrest", "total"]), payment(info.text("ide/forPag")));
    taxes(&mut flow, info);
    original_documents(&mut flow, info);
    new_vehicles(&mut flow, body);
    dangerous_goods(&mut flow, body.at("infModal/aereo"));
    previous_documents(&mut flow, body.at("docAnt"));
    referenced_waybills(&mut flow, info, body);
    billing(&mut flow, body.at("cobr"));
    forecast(&mut flow, info.at("compl/fluxo"));
    insurance(&mut flow, body);
    observations(&mut flow, info);
    modal_details(&mut flow, info, body.at("infModal"));
    let notes = |name| {
        let notes = info.at("compl").all(name).map(|note| labeled(note.attribute("xCampo"), note.text("xTexto")));
        notes.collect::<Vec<_>>().join("\n")
    };
    flow.place(1.0);
    let official = notes("ObsFisco");
    let reserved = "RESERVADO AO FISCO";
    let side = official.is_empty().then_some((reserved, 70.0));
    flow.text_box_beside("USO EXCLUSIVO DO EMISSOR DO CT-E", &notes("ObsCont"), 9.0, side);
    if !official.is_empty() {
        flow.text_box(reserved, &official, 9.0);
    }

    let ide = info.at("ide");
    let operation = format::join([ide.text("CFOP"), ide.text("natOp")], " - ");
    let header = Header {
        acronym: "DACTE",
        description: "Documento Auxiliar do Conhecimento de Transporte Eletrônico",
        number: format::document_number(ide.text("nCT")),
        modal: modal(ide.text("modal")),
        barcode_label: "",
        portal: "Consulta em https://www.cte.fazenda.gov.br/portal",
        contingency: contingency(ide.text("tpEmis")).to_owned(),
        qr_code: source.document.text("infCTeSupl/qrCodCTe"),
        identity: vec![("INSC. SUFRAMA DESTINATÁRIO", info.text("dest/ISUF").to_owned(), 39.0)],
        operation: vec![
            ("CFOP - NATUREZA DA OPERAÇÃO", operation, 2.4),
            ("TIPO DO CT-E", waybill_type(ide.text("tpCTe")).to_owned(), 1.4),
            ("TIPO DO SERVIÇO", service_type(ide.text("tpServ")).to_owned(), 1.4),
        ],
    };
    let title = format!("CT-e {}", header.number);
    flow.finish(title, |canvas, page, total| header.draw(canvas, source, page, total))
}

fn labeled(label: &str, value: &str) -> String {
    if value.is_empty() { String::new() } else { format::join([label, value], ": ") }
}

fn informed<'t>(label: &'t str, value: &str) -> Option<Field<'t>> {
    (!value.is_empty()).then(|| Field::new(label, value, 1.0))
}

fn route(flow: &mut Flow, info: Element) {
    let ide = info.at("ide");
    flow.fields(&[
        Field::new("INÍCIO DA PRESTAÇÃO", format::join([ide.text("UFIni"), ide.text("xMunIni")], " - "), 1.0),
        Field::new("TÉRMINO DA PRESTAÇÃO", format::join([ide.text("UFFim"), ide.text("xMunFim")], " - "), 1.0),
    ]);
    if ide.text("indGlobalizado") == "1" {
        flow.text_box("CT-E GLOBALIZADO: SIM", info.text("infCTeNorm/infGlobalizado/xObs"), SETUP.field_height);
    }
}

fn participants(flow: &mut Flow, info: Element) {
    let sender = info.at("rem");
    let recipient = info.at("dest");
    let dispatcher = info.at("exped");
    let receiver = info.at("receb");
    participant_pair(
        flow,
        ("REMETENTE", sender, sender.at("enderReme")),
        ("DESTINATÁRIO", recipient, recipient.at("enderDest")),
    );
    if dispatcher.exists() || receiver.exists() {
        participant_pair(
            flow,
            ("EXPEDIDOR", dispatcher, dispatcher.at("enderExped")),
            ("RECEBEDOR", receiver, receiver.at("enderReceb")),
        );
    }
}

fn payer(flow: &mut Flow, info: Element) {
    let own = info.first_of(&["toma", "ide/toma4", "ide/toma04"]);
    let code = if own.exists() { own.text("toma") } else { info.first_text(&["ide/toma3/toma", "ide/toma03/toma"]) };
    let (role, participant) = match code {
        "0" => ("REMETENTE", info.at("rem")),
        "1" => ("EXPEDIDOR", info.at("exped")),
        "2" => ("RECEBEDOR", info.at("receb")),
        "3" => ("DESTINATÁRIO", info.at("dest")),
        _ => ("OUTROS", own),
    };
    let person = if own.exists() { own } else { participant };
    let address = person.first_of(&["enderToma", "enderReme", "enderExped", "enderReceb", "enderDest"]);
    let label = format!("TOMADOR DO SERVIÇO ({role})");
    let mut identity = vec![
        Field::new(&label, person.text("xNome"), 2.6).bold(),
        Field::new("CNPJ / CPF", tax_id_of(person), 1.0),
        Field::new("INSCRIÇÃO ESTADUAL", person.text("IE"), 0.9),
        Field::new("FONE", phone(person, address), 0.8),
    ];
    if own.exists() && !own.text("ISUF").is_empty() {
        identity.push(Field::new("INSC. SUFRAMA", own.text("ISUF"), 0.7));
    }
    flow.place(1.0);
    flow.fields(&identity);
    flow.fields(&[
        Field::new("ENDEREÇO", street_line(address), 2.2),
        Field::new("BAIRRO", address.text("xBairro"), 1.0),
        Field::new("MUNICÍPIO - UF", city_line(address), 1.1),
        Field::new("PAÍS", address.text("xPais"), 0.5),
        Field::new("CEP", format::postal_code(address.text("CEP")), 0.5),
    ]);
}

type Participant<'a> = (&'static str, Element<'a>, Element<'a>);

fn participant_pair(flow: &mut Flow, left: Participant, right: Participant) {
    let row = |flow: &mut Flow, fields: fn(Participant) -> Vec<Field<'static>>| {
        let both: Vec<Field> = fields(left).into_iter().chain(fields(right)).collect();
        flow.fields(&both);
    };
    flow.place(1.0);
    row(flow, |(label, person, _)| vec![Field::new(label, person.text("xNome"), 100.0).bold()]);
    row(flow, |(_, _, address)| vec![Field::new("ENDEREÇO", street_line(address), 100.0)]);
    row(flow, |(_, _, address)| {
        vec![
            Field::new("BAIRRO", address.text("xBairro"), 34.0),
            Field::new("MUNICÍPIO - UF", city_line(address), 34.0),
            Field::new("PAÍS", address.text("xPais"), 14.0),
            Field::new("CEP", format::postal_code(address.text("CEP")), 18.0),
        ]
    });
    row(flow, |(_, person, address)| {
        vec![
            Field::new("CNPJ / CPF", tax_id_of(person), 40.0),
            Field::new("INSCRIÇÃO ESTADUAL", person.text("IE"), 30.0),
            Field::new("FONE", phone(person, address), 30.0),
        ]
    });
}

fn phone(person: Element, address: Element) -> String {
    let own = person.text("fone");
    phone_of(address, if own.is_empty() { address.text("fone") } else { own })
}

fn cargo(flow: &mut Flow, cargo: Element, coded: bool) {
    if !cargo.exists() {
        return;
    }
    flow.section("Informações da carga");
    flow.fields(&[
        Field::new("PRODUTO PREDOMINANTE", cargo.text("proPred"), 2.0),
        Field::new("OUTRAS CARACTERÍSTICAS DA CARGA", cargo.text("xOutCat"), 1.0),
        Field::new("VALOR TOTAL DA CARGA", money(cargo.text("vCarga")), 1.0).right(),
    ]);
    let mut quantities: Vec<Element> = cargo.all("infQ").collect();
    let mut take = |units: &[&str], codes: &[&str], word: &str| {
        let found = units.iter().find_map(|unit| {
            quantities.iter().position(|item| {
                let kind = item.text("tpMed");
                let named = if coded { codes.contains(&kind) } else { kind.to_uppercase().contains(word) };
                item.text("cUnid") == *unit && named
            })
        });
        found.map(|index| quantities.remove(index))
    };
    let mut weight = |code: &str, word: &str| take(&["01", "02"], &[code], word).map(kilograms).unwrap_or_default();
    let gross = weight("02", "BRUTO");
    let base = weight("05", "BASE");
    let measured = weight("03", "AFERIDO");
    let volume = take(&["00"], &["00", "01"], "");
    let packages = take(&["03"], &[], "VOLUME").or_else(|| {
        let mut counted = quantities.iter().filter(|item| item.text("cUnid") == "03");
        counted.next().filter(|_| counted.next().is_none()).copied()
    });
    let amount = |item: Option<Element>| item.map(|item| format::quantity(item.text("qCarga"))).unwrap_or_default();
    flow.fields(&[
        Field::new("PESO BRUTO (KG)", gross, 1.0).right(),
        Field::new("PESO BASE CÁLCULO (KG)", base, 1.0).right(),
        Field::new("PESO AFERIDO (KG)", measured, 1.0).right(),
        Field::new("CUBAGEM (M³)", amount(volume), 1.0).right(),
        Field::new("QUANTIDADE DE VOLUMES (UN)", amount(packages), 1.0).right(),
    ]);
    let others = quantities.into_iter().map(|item| {
        let amount = format::quantity(item.text("qCarga"));
        let kind = if coded { measure(item.text("tpMed")) } else { item.text("tpMed") };
        Field::new(kind, format::join([&*amount, unit(item.text("cUnid"))], " "), 1.0).right()
    });
    flow.grid(others, 4);
}

fn kilograms(item: Element) -> String {
    let value = item.text("qCarga");
    let (integer, fraction) = value.split_once('.').unwrap_or((value, ""));
    let numeric = !integer.is_empty() && integer.bytes().chain(fraction.bytes()).all(|b| b.is_ascii_digit());
    if item.text("cUnid") != "02" || !numeric {
        return format::quantity(value);
    }
    let fraction = format!("{fraction:0<3}");
    let (thousandths, rest) = fraction.split_at(3);
    format::quantity(&format!("{integer}{thousandths}.{rest}"))
}

fn deliveries(flow: &mut Flow, info: Element) {
    let mut deliveries = Vec::new();
    let mut documents = Vec::new();
    for delivery in info.all("det") {
        let item = delivery.attribute("nItem");
        let components = delivery
            .all("Comp")
            .map(|part| labeled(part.text("xNome"), &money(part.text("vComp"))))
            .collect::<Vec<_>>();
        deliveries.push(Row {
            cells: vec![
                item.to_owned(),
                delivery.text("xMunIni").to_owned(),
                delivery.text("xMunFim").to_owned(),
                money(delivery.text("vPrest")),
                money(delivery.text("vRec")),
            ],
            note: components.join("  |  "),
        });
        for invoice in delivery.all("infNFe") {
            documents.push(electronic_row(&format!("Item {item} - NF-e"), invoice.text("chNFe")));
        }
        for previous in delivery.all("infDocAnt") {
            let extent = match previous.text("tpPrest") {
                "1" => " (total)",
                "2" => " (parcial)",
                _ => "",
            };
            documents.push(electronic_row(&format!("Item {item} - CT-e{extent}"), previous.text("chCTe")));
            for invoice in previous.all("infNFeTranspParcial") {
                documents.push(electronic_row(&format!("Item {item} - NF-e"), invoice.text("chNFe")));
            }
        }
    }
    if !deliveries.is_empty() {
        flow.section("Prestações por origem e destino");
        flow.table(&DELIVERY_COLUMNS, deliveries);
        document_table(flow, "Documentos vinculados às prestações", documents);
    }
}

fn values(flow: &mut Flow, values: Element, payment: &str) {
    flow.section("Componentes do valor da prestação do serviço");
    let components =
        values.all("Comp").map(|item| Field::new(item.text("xNome"), money(item.text("vComp")), 1.0).right());
    flow.grid(components, 4);
    let mut totals = vec![
        Field::new("VALOR TOTAL DA PRESTAÇÃO DO SERVIÇO", money(values.text("vTPrest")), 1.0).right().bold(),
        Field::new("VALOR A RECEBER", money(values.first_text(&["vRec", "vTRec"])), 1.0).right().bold(),
    ];
    totals.extend(informed("FORMA DE PAGAMENTO", payment));
    flow.fields(&totals);
}

fn taxes(flow: &mut Flow, info: Element) {
    let taxes = info.at("imp");
    let icms = taxes.at("ICMS").children().next().unwrap_or(taxes.at("ICMS"));
    let situation = format::join([icms.text("CST"), icms_situation(icms)], " - ");
    let base = icms.first_text(&["vBC", "vBCSTRet", "vBCOutraUF"]);
    let rate = icms.first_text(&["pICMS", "pICMSSTRet", "pICMSOutraUF"]);
    let value = icms.first_text(&["vICMS", "vICMSSTRet", "vICMSOutraUF"]);
    let reduction = icms.first_text(&["pRedBC", "pRedBCOutraUF"]);
    flow.section("Informações relativas ao imposto");
    flow.fields(&[
        Field::new("CLASSIFICAÇÃO TRIBUTÁRIA DO SERVIÇO", situation, 2.6),
        Field::new("BASE DE CÁLCULO", money(base), 1.1).right(),
        Field::new("ALÍQUOTA DO ICMS (%)", format::percent(rate), 0.9).right(),
        Field::new("VALOR DO ICMS", money(value), 1.1).right(),
        Field::new("% RED. BC. CALC.", format::percent(reduction), 0.8).right(),
        Field::new("VALOR APROX. DOS TRIBUTOS", money(taxes.text("vTotTrib")), 1.2).right(),
    ]);

    let reform = info.first_of(&["total/IBSCBSTot", "imp/IBSCBS"]);
    let amounts: Vec<Field> = [
        ("BASE DE CÁLCULO", reform.first_text(&["gIBSCBS/vBC", "vBCIBSCBS"])),
        ("IBS UF", reform.first_text(&["gIBSCBS/gIBSUF/vIBSUF", "gIBS/gIBSUF/vIBSUF"])),
        ("IBS MUNICÍPIO", reform.first_text(&["gIBSCBS/gIBSMun/vIBSMun", "gIBS/gIBSMun/vIBSMun"])),
        ("VALOR DO IBS", reform.first_text(&["gIBSCBS/vIBS", "gIBS/vIBS"])),
        ("VALOR DA CBS", reform.first_text(&["gIBSCBS/gCBS/vCBS", "gCBS/vCBS"])),
        ("IBS SIMPLES NACIONAL", reform.first_text(&["gTribSN/gIBSSN/vIBSSN", "gTribSN/vIBSSN"])),
        ("CBS SIMPLES NACIONAL", reform.first_text(&["gTribSN/gCBSSN/vCBSSN", "gTribSN/vCBSSN"])),
        ("VALOR TOTAL DO DF-E", info.first_text(&["imp/vTotDFe", "total/vTotDFe"])),
    ]
    .into_iter()
    .filter(|(_, value)| !value.is_empty())
    .map(|(label, value)| Field::new(label, money(value), 1.0).right())
    .collect();
    if !amounts.is_empty() {
        flow.section("IBS / CBS - valores informativos");
        flow.fields(&amounts);
    }
}

fn original_documents(flow: &mut Flow, info: Element) {
    let sender = info.at("rem");
    let legacy = sender.children().filter(|item| ["infNFe", "infNF", "infOutros"].contains(&item.name()));
    let sender = tax_id_of(sender);
    let rows: Vec<Row> = legacy
        .chain(info.at("infCTeNorm/infDoc").children())
        .map(|document| match document.name() {
            "infNFe" => electronic_row("NF-e", document.text("chave")),
            "infDCe" => electronic_row("DC-e", document.text("chave")),
            "infNF" if document.text("mod") == "04" => paper_row("NF de Produtor", &sender, document),
            "infNF" => paper_row("NF", &sender, document),
            _ => paper_row(other_document(document), &sender, document),
        })
        .collect();
    document_table(flow, "Documentos originários", rows);
}

fn new_vehicles(flow: &mut Flow, body: Element) {
    let rows = body.all("veicNovos").map(|vehicle| {
        Row::from([
            vehicle.text("chassi").to_owned(),
            format::join([vehicle.text("cCor"), vehicle.text("xCor")], " - "),
            vehicle.text("cMod").to_owned(),
            money(vehicle.text("vUnit")),
            money(vehicle.text("vFrete")),
        ])
    });
    listing(flow, "Informações sobre os veículos novos transportados", &VEHICLE_COLUMNS, rows.collect());
}

fn dangerous_goods(flow: &mut Flow, air: Element) {
    let rows = air.all("peri").map(|item| {
        Row::from([
            item.text("nONU").to_owned(),
            item.text("qTotEmb").to_owned(),
            format::quantity(item.text("infTotAP/qTotProd")),
            dangerous_unit(item.text("infTotAP/uniAP")).to_owned(),
        ])
    });
    listing(flow, "Informações sobre os artigos perigosos", &DANGEROUS_COLUMNS, rows.collect());
}

fn previous_documents(flow: &mut Flow, previous: Element) {
    for issuer in previous.all("emiDocAnt") {
        flow.section("Documentos de transporte anterior");
        let issuer_fields = [
            Field::new("EMITENTE DO DOCUMENTO ANTERIOR", issuer.text("xNome"), 3.0),
            Field::new("CNPJ / CPF", tax_id_of(issuer), 1.2),
            Field::new("INSCRIÇÃO ESTADUAL", issuer.text("IE"), 1.1),
            Field::new("UF", issuer.text("UF"), 0.4).center(),
        ];
        let tax_id = tax_id_of(issuer);
        let rows = issuer.all("idDocAnt").flat_map(|group| group.children()).map(|document| {
            if document.name() == "idDocAntEle" {
                electronic_row("CT-e", document.first_text(&["chCTe", "chave"]))
            } else {
                paper_row(previous_document(document.text("tpDoc")), &tax_id, document)
            }
        });
        flow.table_under(&issuer_fields, &DOCUMENT_COLUMNS, rows.collect());
    }
}

fn referenced_waybills(flow: &mut Flow, info: Element, body: Element) {
    let replaced = body.at("infCteSub");
    let replaced_title = if replaced.text("indAlteraToma") == "1" {
        "CT-e substituído (com alteração do tomador)"
    } else {
        "CT-e substituído"
    };
    let groups: [(&str, Vec<&str>); 6] = [
        ("CT-e complementado", info.all("infCteComp").map(|item| item.first_text(&["chCTe", "chave"])).collect()),
        (replaced_title, replaced.all("chCte").map(|key| key.value()).collect()),
        ("CT-e de anulação", replaced.all("refCteAnu").map(|key| key.value()).collect()),
        (
            "CT-e referenciado (multa e juros)",
            info.at("ide").all("gMultaJuros").map(|item| item.text("chCTeRef")).collect(),
        ),
        ("CT-e anulado", info.at("infCteAnu").all("chCte").map(|key| key.value()).collect()),
        (
            "CT-e multimodal vinculado",
            body.at("infServVinc").all("infCTeMultimodal").map(|item| item.text("chCTeMultimodal")).collect(),
        ),
    ];
    for (title, keys) in groups {
        document_table(flow, title, keys.into_iter().map(|key| electronic_row("CT-e", key)).collect());
    }
}

fn document_table(flow: &mut Flow, title: &str, rows: Vec<Row>) {
    listing(flow, title, &DOCUMENT_COLUMNS, rows);
}

fn listing(flow: &mut Flow, title: &str, columns: &[Column], rows: Vec<Row>) {
    if !rows.is_empty() {
        flow.section(title);
        flow.table(columns, rows);
    }
}

fn electronic_row(kind: &str, key: &str) -> Row {
    let [issuer, series, number, key] = transport::key_cells(key);
    [kind.to_owned(), issuer, series, number, String::new(), key].into()
}

fn paper_row(kind: &str, issuer: &str, document: Element) -> Row {
    let series = format::join([document.text("serie"), document.text("subser")], "-");
    let issued = format::date(document.text("dEmi"));
    [kind.to_owned(), issuer.to_owned(), series, document.text("nDoc").to_owned(), issued, String::new()].into()
}

fn billing(flow: &mut Flow, billing: Element) {
    if billing.children().next().is_none() {
        return;
    }
    flow.section("Cobrança");
    let invoice = billing.at("fat");
    if invoice.exists() {
        flow.fields(&[
            Field::new("NÚMERO DA FATURA", invoice.text("nFat"), 1.6),
            Field::new("VALOR ORIGINAL", money(invoice.text("vOrig")), 1.0).right(),
            Field::new("VALOR DO DESCONTO", money(invoice.text("vDesc")), 1.0).right(),
            Field::new("VALOR LÍQUIDO", money(invoice.text("vLiq")), 1.0).right(),
        ]);
    }
    let installments = billing.all("dup").map(|item| {
        let due = format::date(item.text("dVenc"));
        let text = format::join([item.text("nDup"), &due, &money(item.text("vDup"))], " - ");
        Field::new("DUPLICATA - VENCIMENTO - VALOR", text, 1.0)
    });
    flow.grid(installments, 4);
}

fn forecast(flow: &mut Flow, route: Element) {
    if !route.exists() {
        return;
    }
    let stops = format::join(route.all("pass").map(|stop| stop.text("xPass")), " › ");
    flow.section("Previsão do fluxo da carga");
    flow.fields(&[
        Field::new("SIGLA OU CÓDIGO INTERNO DA ORIGEM", route.text("xOrig"), 1.0),
        Field::new("SIGLA OU CÓDIGO INTERNO DO DESTINO", route.text("xDest"), 1.0),
    ]);
    if !stops.is_empty() {
        flow.text_box("SIGLA OU CÓDIGO INTERNO DA PASSAGEM", &stops, SETUP.field_height);
    }
}

fn modal_details(flow: &mut Flow, info: Element, modals: Element) {
    for modal in modals.children() {
        match modal.name() {
            "rodo" => road(flow, modal, &tax_id_of(info.at("emit"))),
            "aereo" => air(flow, info, modal),
            "aquav" => waterway(flow, info, modal),
            "ferrov" => railway(flow, modal),
            "multimodal" => multimodal(flow, modal),
            _ => {}
        }
    }
}

fn road(flow: &mut Flow, road: Element, issuer: &str) {
    flow.section("Informações específicas do modal rodoviário");
    let mut fields = vec![Field::new("RNTRC DA EMPRESA", road.text("RNTRC"), 1.0)];
    fields.extend(informed("CIOT", road.text("CIOT")));
    fields.extend(informed("LOTAÇÃO", full_load(road.text("lota"))));
    fields.extend(informed("DATA PREVISTA DE ENTREGA", &format::date(road.text("dPrev"))));
    flow.fields(&fields);
    let drivers = road
        .all("moto")
        .map(|driver| Field::new("MOTORISTA", format::join([driver.text("xNome"), &tax_id_of(driver)], " - "), 1.0));
    flow.grid(drivers, 2);
    let seals = format::join(road.all("lacRodo").map(|seal| seal.text("nLacre")), ", ");
    if !seals.is_empty() {
        flow.text_box("LACRES", &seals, SETUP.field_height);
    }
    let vehicles = road.all("veic").map(|vehicle| {
        let owner = vehicle.at("prop");
        Row::from([
            vehicle_type(vehicle.text("tpVeic")).to_owned(),
            vehicle.text("placa").to_owned(),
            vehicle.text("UF").to_owned(),
            vehicle.text("RENAVAM").to_owned(),
            owner.text("RNTRC").to_owned(),
            format::join([owner.text("xNome"), &tax_id_of(owner)], " - "),
        ])
    });
    listing(flow, "Veículos", &ROAD_VEHICLE_COLUMNS, vehicles.collect());
    let tolls = road.all("valePed").map(|toll| {
        let payer = format::tax_id(toll.text("CNPJPg"));
        Row::from([
            format::tax_id(toll.text("CNPJForn")),
            toll.text("nCompra").to_owned(),
            if payer.is_empty() { issuer.to_owned() } else { payer },
            money(toll.text("vValePed")),
        ])
    });
    listing(flow, "Vale-pedágio", &TOLL_COLUMNS, tolls.collect());
}

fn insurance(flow: &mut Flow, body: Element) {
    let rows = body.all("seg").map(|policy| {
        Row::from([
            insurance_party(policy.text("respSeg")).to_owned(),
            policy.text("xSeg").to_owned(),
            policy.text("nApol").to_owned(),
            policy.text("nAver").to_owned(),
            money(policy.text("vCarga")),
        ])
    });
    listing(flow, "Informações de seguro da carga", &INSURANCE_COLUMNS, rows.collect());
}

fn air(flow: &mut Flow, info: Element, air: Element) {
    let ide = info.at("ide");
    flow.section("Informações específicas do modal aéreo");
    flow.fields(&[
        Field::new("NÚMERO OPERACIONAL DO CONHECIMENTO AÉREO", air.text("nOCA"), 1.5),
        Field::new("NÚMERO DA MINUTA", air.text("nMinu"), 1.0),
        Field::new("CLASSE DA TARIFA", tariff_class(air.text("tarifa/CL")), 1.1),
        Field::new("CÓDIGO DA TARIFA", air.text("tarifa/cTar"), 0.8),
        Field::new("VALOR DA TARIFA", money(air.text("tarifa/vTar")), 0.9).right(),
        Field::new("DATA PREVISTA DE ENTREGA", format::date(air.text("dPrevAereo")), 0.9),
    ]);
    flow.fields(&[
        Field::new("RETIRA", pickup(ide.text("retira")), 0.4),
        Field::new("DADOS RELATIVOS À RETIRADA DA CARGA", ide.text("xDetRetira"), 2.6),
        Field::new("CARACTERÍSTICA ADICIONAL DO SERVIÇO", info.text("compl/xCaracSer"), 1.5),
        Field::new("DIMENSÃO", air.text("natCarga/xDime"), 0.9),
    ]);
    let handling: Vec<&str> = air.at("natCarga").all("cInfManu").map(|code| handling(code.value())).collect();
    if !handling.is_empty() {
        flow.text_box("INFORMAÇÕES DE MANUSEIO", &format::join(handling, "\n"), SETUP.field_height);
    }
}

fn waterway(flow: &mut Flow, info: Element, waterway: Element) {
    flow.section("Informações específicas do modal aquaviário");
    flow.fields(&[
        Field::new("IDENTIFICAÇÃO DO NAVIO / REBOCADOR", waterway.text("xNavio"), 1.5),
        Field::new(
            "IDENTIFICAÇÃO DA BALSA",
            format::join(waterway.all("balsa").map(|barge| barge.text("xBalsa")), ", "),
            1.5,
        ),
        Field::new("VALOR DO AFRMM", money(waterway.text("vAFRMM")), 0.6).right(),
    ]);
    let containers = waterway.all("detCont").map(|container| {
        let seals = format::join(container.all("lacre").map(|seal| seal.text("nLacre")), ", ");
        Row::from([container.text("nCont").to_owned(), seals])
    });
    listing(flow, "Detalhamento dos contêineres", &CONTAINER_COLUMNS, containers.collect());

    let sender = tax_id_of(info.at("rem"));
    let mut documents = Vec::new();
    for container in waterway.all("detCont") {
        for document in container.at("infDoc").children() {
            let (kind, [issuer, series, number, key]) = match document.name() {
                "infNFe" => ("NF-e", transport::key_cells(document.text("chave"))),
                _ => {
                    let [series, number] = ["serie", "nDoc"].map(|name| document.text(name).to_owned());
                    ("NF", [sender.clone(), series, number, String::new()])
                }
            };
            documents.push(Row::from([
                container.text("nCont").to_owned(),
                kind.to_owned(),
                issuer,
                series,
                number,
                key,
            ]));
        }
    }
    listing(flow, "Documentos por contêiner", &CONTAINER_DOCUMENT_COLUMNS, documents);
}

fn railway(flow: &mut Flow, railway: Element) {
    let mutual = railway.at("trafMut");
    flow.section("Informações específicas do modal ferroviário");
    flow.fields(&[
        Field::new("TIPO DE TRÁFEGO", traffic(railway.text("tpTraf")), 1.0),
        Field::new("FLUXO FERROVIÁRIO", railway.text("fluxo"), 0.8),
        Field::new("FERROVIA RESPONSÁVEL PELO FATURAMENTO", railway_end(mutual.text("respFat")), 1.3),
        Field::new("FERROVIA EMITENTE DO CT-E", railway_end(mutual.text("ferrEmi")), 1.2),
        Field::new("VALOR DO FRETE", money(railway.first_text(&["vFrete", "trafMut/vFrete"])), 0.8).right(),
    ]);
    let involved = mutual.all("ferroEnv").map(|company| {
        Row::from([
            company.text("cInt").to_owned(),
            tax_id_of(company),
            company.text("IE").to_owned(),
            company.text("xNome").to_owned(),
        ])
    });
    listing(flow, "Informações das ferrovias envolvidas", &RAILWAY_COLUMNS, involved.collect());
}

fn multimodal(flow: &mut Flow, multimodal: Element) {
    let insurance = multimodal.at("seg");
    flow.section("Informações específicas do modal multimodal");
    flow.fields(&[
        Field::new("NÚMERO DO CERTIFICADO DO OPERADOR (COTM)", multimodal.text("COTM"), 2.0),
        Field::new("INDICADOR NEGOCIÁVEL", negotiable(multimodal.text("indNegociavel")), 1.0),
    ]);
    if insurance.exists() {
        flow.fields(&[
            Field::new("NOME DA SEGURADORA", insurance.text("infSeg/xSeg"), 1.6),
            Field::new("CNPJ DA SEGURADORA", tax_id_of(insurance.at("infSeg")), 0.8),
            Field::new("NÚMERO DA APÓLICE", insurance.text("nApol"), 0.8),
            Field::new("NÚMERO DA AVERBAÇÃO", insurance.text("nAver"), 0.8),
        ]);
    }
}

fn observations(flow: &mut Flow, info: Element) {
    let ide = info.at("ide");
    let parts = [
        &labeled("Início da contingência", &format::date_time(ide.text("dhCont"))),
        &labeled("Motivo da contingência", ide.text("xJust")),
        info.text("imp/infAdFisco"),
        info.text("compl/xObs"),
    ];
    flow.place(1.0);
    flow.text_box("OBSERVAÇÕES GERAIS", &format::join(parts, "\n"), 9.0);
}

fn payment(code: &str) -> &str {
    match code {
        "0" => "0 - Pago",
        "1" => "1 - A pagar",
        "2" => "2 - Outros",
        other => other,
    }
}

fn full_load(code: &str) -> &str {
    match code {
        "0" => "NÃO",
        "1" => "SIM",
        other => other,
    }
}

fn vehicle_type(code: &str) -> &str {
    match code {
        "0" => "Tração",
        "1" => "Reboque",
        other => other,
    }
}

fn insurance_party(code: &str) -> &str {
    match code {
        "0" => "0 - Remetente",
        "1" => "1 - Expedidor",
        "2" => "2 - Recebedor",
        "3" => "3 - Destinatário",
        "4" => "4 - Emitente do CT-e",
        "5" => "5 - Tomador do Serviço",
        other => other,
    }
}

fn contingency(emission: &str) -> &'static str {
    match emission {
        "2" => "EMITIDO EM CONTINGÊNCIA OFF-LINE",
        "4" => "DACTE impresso em contingência - EPEC regularmente recebido pela SVC",
        "5" => "DACTE em Contingência - impresso em decorrência de problemas técnicos",
        _ => "",
    }
}

fn modal(code: &str) -> &str {
    match code {
        "01" => "Rodoviário",
        "02" => "Aéreo",
        "03" => "Aquaviário",
        "04" => "Ferroviário",
        "05" => "Dutoviário",
        "06" => "Multimodal",
        other => other,
    }
}

fn waybill_type(code: &str) -> &str {
    match code {
        "0" => "0 - CT-e Normal",
        "1" => "1 - CT-e de Complemento de Valores",
        "2" => "2 - CT-e de Anulação",
        "3" => "3 - CT-e de Substituição",
        "5" => "5 - CT-e Simplificado",
        "6" => "6 - Substituição CT-e Simplificado",
        other => other,
    }
}

fn service_type(code: &str) -> &str {
    match code {
        "0" => "0 - Normal",
        "1" => "1 - Subcontratação",
        "2" => "2 - Redespacho",
        "3" => "3 - Redespacho Intermediário",
        "4" => "4 - Serviço Vinculado a Multimodal",
        other => other,
    }
}

fn unit(code: &str) -> &str {
    match code {
        "00" => "M³",
        "01" => "KG",
        "02" => "TON",
        "03" => "UN",
        "04" => "LITROS",
        "05" => "MMBTU",
        other => other,
    }
}

fn measure(code: &str) -> &str {
    match code {
        "00" => "Cubagem da NF-e",
        "01" => "Cubagem aferida pelo transportador",
        "02" => "Peso bruto da NF-e",
        "03" => "Peso bruto aferido pelo transportador",
        "04" => "Peso cubado",
        "05" => "Peso base do cálculo do frete",
        "06" => "Peso para uso operacional",
        "07" => "Caixas",
        "08" => "Paletes",
        "09" => "Sacas",
        "10" => "Containers",
        "11" => "Rolos",
        "12" => "Bombonas",
        "13" => "Latas",
        "14" => "Litragem",
        "15" => "Milhão de BTU",
        "99" => "Outros",
        other => other,
    }
}

fn tariff_class(code: &str) -> &str {
    match code {
        "M" => "M - Tarifa Mínima",
        "G" => "G - Tarifa Geral",
        "E" => "E - Tarifa Específica",
        other => other,
    }
}

fn pickup(code: &str) -> &str {
    match code {
        "0" => "SIM",
        "1" => "NÃO",
        other => other,
    }
}

fn handling(code: &str) -> &str {
    match code {
        "01" => "01 - Certificado do expedidor para embarque de animal vivo",
        "02" => "02 - Artigo perigoso conforme Declaração do Expedidor anexa",
        "03" => "03 - Somente em aeronave cargueira",
        "04" => "04 - Artigo perigoso - declaração do expedidor não requerida",
        "05" => "05 - Artigo perigoso em quantidade isenta",
        "06" => "06 - Gelo seco para refrigeração",
        "07" => "07 - Não restrito",
        "08" => "08 - Artigo perigoso em carga consolidada",
        "09" => "09 - Autorização da autoridade governamental anexa",
        "10" => "10 - Baterias de íons de lítio em conformidade com a Seção II da PI965 - CAO",
        "11" => "11 - Baterias de íons de lítio em conformidade com a Seção II da PI966",
        "12" => "12 - Baterias de íons de lítio em conformidade com a Seção II da PI967",
        "13" => "13 - Baterias de metal lítio em conformidade com a Seção II da PI968 - CAO",
        "14" => "14 - Baterias de metal lítio em conformidade com a Seção II da PI969",
        "15" => "15 - Baterias de metal lítio em conformidade com a Seção II da PI970",
        "99" => "99 - Outro",
        other => other,
    }
}

fn dangerous_unit(code: &str) -> &str {
    match code {
        "1" => "KG",
        "2" => "KG G (quilograma bruto)",
        "3" => "LITROS",
        "4" => "TI (índice de transporte para radioativos)",
        "5" => "Unidades",
        other => other,
    }
}

fn traffic(code: &str) -> &str {
    match code {
        "0" => "0 - Próprio",
        "1" => "1 - Mútuo",
        "2" => "2 - Rodoferroviário",
        "3" => "3 - Rodoviário",
        other => other,
    }
}

fn railway_end(code: &str) -> &str {
    match code {
        "1" => "1 - Ferrovia de origem",
        "2" => "2 - Ferrovia de destino",
        other => other,
    }
}

fn negotiable(code: &str) -> &str {
    match code {
        "0" => "0 - Não negociável",
        "1" => "1 - Negociável",
        other => other,
    }
}

fn icms_situation<'a>(icms: Element<'a>) -> &'a str {
    match (icms.name(), icms.text("CST")) {
        ("ICMS00", _) => "Tributação normal ICMS",
        ("ICMS20", _) => "Tributação com BC reduzida do ICMS",
        ("ICMS45", "40") => "ICMS isenção",
        ("ICMS45", "41") => "ICMS não tributada",
        ("ICMS45", "51") => "ICMS diferido",
        ("ICMS60", _) => "ICMS cobrado por substituição tributária",
        ("ICMS90", _) => "ICMS outros",
        ("ICMSOutraUF", _) => "ICMS Outra UF",
        ("ICMSSN", _) => "Simples Nacional",
        _ => "",
    }
}

fn other_document<'a>(document: Element<'a>) -> &'a str {
    match (document.text("tpDoc"), document.text("descOutros")) {
        ("00", _) => "Declaração",
        ("10", _) => "Dutoviário",
        ("59", _) => "CF-e SAT",
        ("65", _) => "NFC-e",
        ("99", "") => "Outros",
        (code, "") => code,
        (_, description) => description,
    }
}

fn previous_document(code: &str) -> &str {
    match code {
        "00" => "CTRC",
        "01" => "CTAC",
        "02" => "ACT",
        "03" => "NF Modelo 7",
        "04" => "NF Modelo 27",
        "05" => "Conhecimento Aéreo Nacional",
        "06" => "CTMC",
        "07" => "ATRE",
        "08" => "DTA",
        "09" => "Conhecimento Aéreo Internacional",
        "10" => "Conhecimento - Carta de Porte Internacional",
        "11" => "Conhecimento Avulso",
        "12" => "TIF",
        "13" => "BL",
        "99" => "Outros",
        other => other,
    }
}
