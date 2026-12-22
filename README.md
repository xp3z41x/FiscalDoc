<img src="assets/logo.svg" width="96" alt="">

# FiscalDoc

Visualizador e impressor de documentos fiscais eletrônicos brasileiros para Windows.
Abre o XML, desenha o documento auxiliar e imprime. Não usa rede e não grava nada.

| Arquivo | Representação |
|---|---|
| NF-e (modelo 55) | DANFE, A4 retrato; DANFE Simplificado Tipo 2, bobina de 80 mm, quando o XML indica esse formato |
| NFC-e (modelo 65) | DANFE NFC-e, bobina de 80 mm |
| CT-e e CT-e Simplificado (modelo 57) | DACTE, A4 retrato |
| MDF-e (modelo 58) | DAMDFE, A4 retrato |
| Eventos de NF-e, NFC-e, CT-e e MDF-e | Folha A4 com os dados do evento |

## Uso

Abra o XML pelo botão **Abrir**, arrastando-o para a janela ou pelo menu **Abrir com** do Windows.

| Atalho | Ação |
|---|---|
| Ctrl+O / Ctrl+P | Abrir / imprimir |
| Ctrl+roda, Ctrl++ / Ctrl+- | Zoom |
| Ctrl+0 | Tamanho real |
| Page Up / Page Down | Página anterior / próxima |
| Tab, Enter | Percorrer e acionar os botões |

A impressão sai em tamanho real sempre que a área imprimível da impressora permitir.

## Placa de vídeo ou processador

O FiscalDoc desenha com a placa de vídeo e passa sozinho para o processador quando ela não existe ou falha.
O resultado é o mesmo nos dois modos. A impressão usa sempre o processador.

Para usar só o processador, crie uma cópia do atalho e acrescente `--cpu` ao destino dela:

```powershell
fiscaldoc.exe --cpu nota.xml
```

Use uma cópia porque a atualização recria o atalho original. A opção vale só para ela: um XML aberto pelo Explorador começa pela placa de vídeo.

## Compilar

Requer Windows 10 versão 1607 ou posterior e Rust com o toolchain MSVC.

```powershell
cargo build --release
```

O instalador é gerado com o [Inno Setup 6](https://jrsoftware.org/isdl.php), em `dist`:

```powershell
iscc installer\fiscaldoc.iss
```

## Desenvolver

```powershell
cargo test
```

Para conferir o desenho sem abrir a janela, gere uma imagem PNG de cada página:

```powershell
cargo run --example snapshot -- target\paginas tests\samples\nfe-homologacao.xml
```

| Módulo | Papel |
|---|---|
| `xml`, `format`, `access_key` | leitura do arquivo e formatação dos valores |
| `text`, `canvas`, `flow` | medição de texto, desenho em milímetros e paginação |
| `documents` | um layout por tipo de documento |
| `render` | desenho das páginas com Direct2D, na tela e no papel |
| `graphics` | efeito de vidro e qualidade do texto, sem depender das preferências visuais do Windows |
| `chrome`, `scroll`, `window` | botões, rolagem e janela |
| `print` | impressão |

Os arquivos em `tests/samples` contêm apenas dados fictícios.

## Licença

[MIT](LICENSE)
