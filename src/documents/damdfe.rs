use super::transport::{self, Header, SETUP};
use super::{Source, tax_id_of};
use crate::canvas::Document;
use crate::flow::{Column, Field, Flow, Row};
use crate::format::{self, quantity};
use crate::text::Fonts;
use crate::xml::Element;

const VEHICLE_COLUMNS: [Column; 7] = [
    Column::text("VEÍCULO", 2.0),
    Column::code("PLACA", 1.0),
    Column::code("UF", 0.5),
    Column::code("RNTRC", 1.0),
    Column::code("RENAVAM", 1.3),
    Column::number("TARA (KG)", 1.0),
    Column::number("CAPACIDADE (KG)", 1.0),
];

const TOLL_COLUMNS: [Column; 4] = [
    Column::code("RESPONSÁVEL CNPJ/CPF", 1.0),
    Column::code("FORNECEDOR CNPJ", 1.0),
    Column::code("Nº COMPROVANTE", 1.0),
    Column::number("VALOR", 0.6),
];

const WAGON_COLUMNS: [Column; 4] = [
    Column::code("SÉRIE DE IDENTIFICAÇÃO", 1.0),
    Column::code("NÚMERO DE IDENTIFICAÇÃO", 1.0),
    Column::code("SEQUÊNCIA", 1.0),
    Column::number("TONELADA ÚTIL", 1.0),
];

const TERMINAL_COLUMNS: [Column; 3] =
    [Column::text("TERMINAL", 1.0), Column::code("CÓDIGO", 1.0), Column::text("NOME", 5.0)];

const CONVOY_COLUMNS: [Column; 2] = [Column::code("CÓDIGO DA EMBARCAÇÃO", 1.0), Column::text("BALSA", 6.0)];

const DOCUMENT_COLUMNS: [Column; 6] = [
    Column::text("MUNICÍPIO DE DESCARREGAMENTO", 44.0),
    Column::code("TIPO", 12.0),
    Column::code("CNPJ/CPF DO EMITENTE", 30.0),
    Column::code("SÉRIE", 10.0),
    Column::code("NÚMERO", 18.0),
    Column::code("CHAVE DE ACESSO", 86.0),
];

pub fn render(source: &Source, fonts: &Fonts) -> Document {
    let info = source.info;
    let ide = info.at("ide");
    let mut flow = Flow::new(fonts, SETUP);
    totals(&mut flow, info);
    journey(&mut flow, ide);
    let mut operation = vec![
        ("TIPO DO EMITENTE", issuer_type(ide.text("tpEmit")).to_owned(), 2.6),
        ("INÍCIO DA VIAGEM", format::date_time(ide.text("dhIniViagem")), 1.0),
    ];
    for mode in info.at("infModal").children() {
        match mode.name() {
            "rodo" => {
                operation.insert(1, ("RNTRC", issuer_rntrc(mode).to_owned(), 0.8));
                vehicles(&mut flow, mode);
                let operation_codes = format::join(mode.all("CIOT").map(|code| code.value()), ", ");
                if !operation_codes.is_empty() {
                    flow.text_box("CIOT", &operation_codes, SETUP.field_height);
                }
                tolls(&mut flow, mode, &tax_id_of(info.at("emit")));
            }
            "aereo" => flight(&mut flow, mode),
            "aquav" => vessel(&mut flow, mode),
            "ferrov" => train(&mut flow, mode),
            _ => {}
        }
    }
    documents(&mut flow, info.at("infDoc"));
    flow.place(1.0);
    let notes = info.at("infAdic");
    let observations = format::join([notes.text("infAdFisco"), notes.text("infCpl")], "\n");
    flow.text_box("OBSERVAÇÕES GERAIS", &observations, 16.0);

    let header = Header {
        acronym: "DAMDFE",
        description: "Documento Auxiliar de Manifesto Eletrônico de Documentos Fiscais",
        number: format::document_number(ide.text("nMDF")),
        modal: modal(ide.text("modal")),
        barcode_label: "CONTROLE DO FISCO",
        portal: "Consulte em https://dfe-portal.svrs.rs.gov.br/MDFe/consulta",
        contingency: contingency(source),
        qr_code: source.document.text("infMDFeSupl/qrCodMDFe"),
        identity: vec![
            ("UF CARREG.", ide.text("UFIni").to_owned(), 18.0),
            ("UF DESCARREG.", ide.text("UFFim").to_owned(), 21.0),
        ],
        operation,
    };
    let title = format!("MDF-e {}", header.number);
    flow.finish(title, |canvas, page, total| header.draw(canvas, source, page, total))
}

fn journey(flow: &mut Flow, ide: Element) {
    let loading = format::join(ide.all("infMunCarrega").map(|city| city.text("xMunCarrega")), ", ");
    let route = format::join(ide.all("infPercurso").map(|state| state.text("UFPer")), " › ");
    flow.text_box("MUNICÍPIOS DE CARREGAMENTO", &loading, SETUP.field_height);
    if !route.is_empty() {
        flow.text_box("UF DE PERCURSO", &route, SETUP.field_height);
    }
}

fn issuer_rntrc<'a>(road: Element<'a>) -> &'a str {
    road.first_text(&["infANTT/RNTRC", "RNTRC"])
}

fn vehicles(flow: &mut Flow, road: Element) {
    flow.section("Veículos e condutores");
    let row = |kind: &str, vehicle: Element| -> Row {
        let owner = vehicle.at("prop");
        let is_own = vehicle.exists() && !owner.exists();
        let rntrc = if is_own { issuer_rntrc(road) } else { owner.text("RNTRC") };
        [
            kind.to_owned(),
            vehicle.text("placa").to_owned(),
            vehicle.text("UF").to_owned(),
            rntrc.to_owned(),
            vehicle.text("RENAVAM").to_owned(),
            quantity(vehicle.text("tara")),
            quantity(vehicle.text("capKG")),
        ]
        .into()
    };
    let truck = road.at("veicTracao");
    let rows = std::iter::once(row("Tração", truck)).chain(road.all("veicReboque").map(|it| row("Reboque", it)));
    flow.table(&VEHICLE_COLUMNS, rows.collect());
    let drivers = truck
        .all("condutor")
        .map(|driver| Field::new("CONDUTOR", format::join([driver.text("xNome"), &tax_id_of(driver)], " - "), 1.0));
    flow.grid(drivers, 2);
}

fn tolls(flow: &mut Flow, road: Element, issuer: &str) {
    let rows: Vec<Row> = road
        .first_of(&["infANTT/valePed", "valePed"])
        .all("disp")
        .map(|toll| {
            let payer = format::tax_id(toll.first_text(&["CNPJPg", "CPFPg"]));
            [
                if payer.is_empty() { issuer.to_owned() } else { payer },
                format::tax_id(toll.text("CNPJForn")),
                toll.text("nCompra").to_owned(),
                format::money(toll.text("vValePed")),
            ]
            .into()
        })
        .collect();
    list(flow, "Vale-pedágio", &TOLL_COLUMNS, rows);
}

fn flight(flow: &mut Flow, air: Element) {
    flow.section("Aeronave, voo e aeródromos");
    flow.fields(&[
        Field::new("MARCA DE NACIONALIDADE", air.text("nac"), 1.0),
        Field::new("MARCA DE MATRÍCULA", air.text("matr"), 1.0),
        Field::new("NÚMERO DO VOO", air.text("nVoo"), 1.0),
        Field::new("DATA DO VOO", format::date(air.text("dVoo")), 1.0),
        Field::new("AERÓDROMO DE EMBARQUE", air.text("cAerEmb"), 1.0),
        Field::new("AERÓDROMO DE DESTINO", air.text("cAerDes"), 1.0),
    ]);
}

fn vessel(flow: &mut Flow, water: Element) {
    flow.section("Embarcação");
    flow.fields(&[
        Field::new("EMBARCAÇÃO", format::join([water.text("cEmbar"), water.text("xEmbar")], " - "), 4.0),
        Field::new("NÚMERO DA VIAGEM", water.text("nViag"), 1.0),
        Field::new("PORTO DE EMBARQUE", water.text("cPrtEmb"), 1.0),
        Field::new("PORTO DE DESTINO", water.text("cPrtDest"), 1.0),
    ]);
    let terminals = |kind: &str, group: &str, code: &str, name: &str| -> Vec<Row> {
        let row = |it: Element| [kind.to_owned(), it.text(code).to_owned(), it.text(name).to_owned()].into();
        water.all(group).map(row).collect()
    };
    let mut rows = terminals("Carregamento", "infTermCarreg", "cTermCarreg", "xTermCarreg");
    rows.extend(terminals("Descarregamento", "infTermDescarreg", "cTermDescarreg", "xTermDescarreg"));
    list(flow, "Dados do terminal", &TERMINAL_COLUMNS, rows);
    let convoy =
        water.all("infEmbComb").map(|it| [it.text("cEmbComb").to_owned(), it.text("xBalsa").to_owned()].into());
    list(flow, "Embarcações do comboio", &CONVOY_COLUMNS, convoy.collect());
    let empty_transport = water
        .all("infUnidTranspVazia")
        .map(|it| unit_name(transport_unit(it.text("tpUnidTranspVazia")), it.text("idUnidTranspVazia")));
    let empty_cargo = water
        .all("infUnidCargaVazia")
        .map(|it| unit_name(cargo_unit(it.text("tpUnidCargaVazia")), it.text("idUnidCargaVazia")));
    let units = empty_transport.chain(empty_cargo).collect::<Vec<_>>().join(", ");
    if !units.is_empty() {
        flow.text_box("UNIDADES DE TRANSPORTE E DE CARGA VAZIAS", &units, SETUP.field_height);
    }
}

fn train(flow: &mut Flow, rail: Element) {
    let train = rail.at("trem");
    flow.section("Informações da composição do trem");
    flow.fields(&[
        Field::new("PREFIXO DO TREM", train.text("xPref"), 1.0),
        Field::new("DATA E HORA", format::date_time(train.text("dhTrem")), 1.0),
        Field::new("ORIGEM DO TREM", train.text("xOri"), 1.0),
        Field::new("DESTINO DO TREM", train.text("xDest"), 1.0),
        Field::new("QTD. DE VAGÕES CARREGADOS", train.text("qVag"), 1.0).right(),
    ]);
    let wagons = rail.all("vag").map(|wagon| {
        [
            wagon.text("serie").to_owned(),
            wagon.text("nVag").to_owned(),
            wagon.text("nSeq").to_owned(),
            quantity(wagon.text("TU")),
        ]
        .into()
    });
    list(flow, "Informações dos vagões", &WAGON_COLUMNS, wagons.collect());
}

fn list(flow: &mut Flow, title: &str, columns: &[Column], rows: Vec<Row>) {
    if !rows.is_empty() {
        flow.section(title);
        flow.table(columns, rows);
    }
}

fn totals(flow: &mut Flow, info: Element) {
    let totals = info.at("tot");
    let weight = match totals.text("cUnid") {
        "01" => "PESO TOTAL (KG)",
        "02" => "PESO TOTAL (TON)",
        _ => "PESO TOTAL",
    };
    let count = |label, name| Field::new(label, totals.text(name), 0.6).right();
    let mut fields = vec![count("QTD. CT-E", "qCTe"), count("QTD. NF-E", "qNFe"), count("QTD. MDF-E", "qMDFe")];
    let paper = [("QTD. CT", "qCT"), ("QTD. NF", "qNF")];
    fields
        .extend(paper.into_iter().filter(|(_, name)| totals.at(name).exists()).map(|(label, name)| count(label, name)));
    fields.extend([
        Field::new(weight, quantity(totals.text("qCarga")), 1.1).right(),
        Field::new("VALOR TOTAL DA CARGA", format::money(totals.text("vCarga")), 1.3).right().bold(),
        Field::new("PRODUTO PREDOMINANTE", info.text("prodPred/xProd"), 2.6),
    ]);
    flow.fields(&fields);
    let seals = info.all("lacres").chain(info.at("infModal/rodo").all("lacRodo"));
    let seals = format::join(seals.map(|seal| seal.text("nLacre")), ", ");
    if !seals.is_empty() {
        flow.text_box("LACRES", &seals, SETUP.field_height);
    }
}

fn documents(flow: &mut Flow, documents: Element) {
    let rows = documents.all("infMunDescarga").flat_map(|city| {
        city.children().filter_map(move |document| {
            let electronic = |key| transport::key_cells(document.text(key));
            let (kind, [issuer, series, number, key]) = match document.name() {
                "infCTe" => ("CT-e", electronic("chCTe")),
                "infNFe" => ("NF-e", electronic("chNFe")),
                "infMDFeTransp" => ("MDF-e", electronic("chMDFe")),
                "infCT" => ("CT", paper_cells(document, "nCT")),
                "infNF" => ("NF", paper_cells(document, "nNF")),
                _ => return None,
            };
            let cells = vec![city.text("xMunDescarga").to_owned(), kind.to_owned(), issuer, series, number, key];
            Some(Row { cells, note: linked_units(document) })
        })
    });
    list(flow, "Documentos fiscais vinculados ao manifesto", &DOCUMENT_COLUMNS, rows.collect());
}

fn paper_cells(document: Element, number: &str) -> [String; 4] {
    let series = format::join([document.text("serie"), document.text("subser")], "-");
    [tax_id_of(document), series, document.text(number).to_owned(), String::new()]
}

fn linked_units(document: Element) -> String {
    let units = document.all("infUnidTransp").map(|unit| {
        let transport = unit_name(transport_unit(unit.text("tpUnidTransp")), unit.text("idUnidTransp"));
        let cargo =
            unit.all("infUnidCarga").map(|it| unit_name(cargo_unit(it.text("tpUnidCarga")), it.text("idUnidCarga")));
        let cargo = cargo.collect::<Vec<_>>().join(", ");
        let cargo = if cargo.is_empty() { cargo } else { format!("Unidades de carga: {cargo}") };
        format::join([&*format!("Unidade de transporte: {transport}"), &cargo], " - ")
    });
    units.collect::<Vec<_>>().join("  |  ")
}

fn unit_name(kind: &str, id: &str) -> String {
    format::join([kind, id], " ")
}

fn transport_unit(code: &str) -> &str {
    match code {
        "1" => "Rodoviário Tração",
        "2" => "Rodoviário Reboque",
        "3" => "Navio",
        "4" => "Balsa",
        "5" => "Aeronave",
        "6" => "Vagão",
        "7" => "Outros",
        other => other,
    }
}

fn cargo_unit(code: &str) -> &str {
    match code {
        "1" => "Container",
        "2" => "ULD",
        "3" => "Pallet",
        "4" => "Outros",
        other => other,
    }
}

fn contingency(source: &Source) -> String {
    let ide = source.info.at("ide");
    if ide.text("tpEmis") != "2" {
        return String::new();
    }
    let notice = "EMISSÃO EM CONTINGÊNCIA";
    if !source.protocol.text("nProt").is_empty() {
        return notice.to_owned();
    }
    let issued = format::date_time(ide.text("dhEmi"));
    format!("{notice}\nObrigatória a autorização em 168 horas após esta emissão ({issued})")
}

fn issuer_type(code: &str) -> &str {
    match code {
        "1" => "1 - Prestador de serviço de transporte",
        "2" => "2 - Transportador de carga própria",
        "3" => "3 - Prestador de serviço de transporte que emitirá CT-e Globalizado",
        other => other,
    }
}

fn modal(code: &str) -> &str {
    match code {
        "1" => "Modelo Rodoviário de Carga",
        "2" => "Modelo Aéreo de Carga",
        "3" => "Modelo Aquaviário de Carga",
        "4" => "Modelo Ferroviário de Carga",
        other => other,
    }
}
