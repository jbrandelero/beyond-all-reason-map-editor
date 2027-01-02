<div align="center">

<img src="assets/icon.png" width="96" alt="">

# Cartograph

Um editor de mapas para [Beyond All Reason](https://www.beyondallreason.info), em um só programa.<br>Modele o terreno, distribua metal e bases, teste as rotas e exporte o `.sd7` pronto.

[![Build](https://github.com/jbrandelero/beyond-all-reason-map-editor/actions/workflows/build.yml/badge.svg)](https://github.com/jbrandelero/beyond-all-reason-map-editor/actions/workflows/build.yml)
[![Release](https://img.shields.io/github/v/release/jbrandelero/beyond-all-reason-map-editor?color=ff8a3d)](https://github.com/jbrandelero/beyond-all-reason-map-editor/releases/latest)
[![GPL v2+](https://img.shields.io/badge/license-GPL--2.0--or--later-4f9be0)](LICENSE)

[English](README.md) · **Português** · [Español](README.es.md)

<img src="docs/editor.png" alt="O editor com um mapa de vale gerado, em 3D">

</div>

Fazer um mapa para o BAR costuma exigir várias ferramentas: uma para o terreno, uma para pintar, uma para compilar e um editor de texto para as configurações. O Cartograph faz tudo em uma janela, e a simetria escolhida vale para tudo o que você fizer. Roda em Windows, Linux e macOS, com interface em inglês e espanhol.

## Baixar

| | |
|---|---|
| **Windows** | `windows-x64.zip` |
| **Linux** | `linux-x64.tar.gz` |
| **macOS** | `macos-universal.zip` |

**[Baixe a versão mais recente](https://github.com/jbrandelero/beyond-all-reason-map-editor/releases/latest)**. Descompacte e abra o `bar-map-editor`. Não precisa instalar nada. O programa usa OpenGL 3.3.

Os programas não têm assinatura digital. No Windows, escolha **Mais informações → Executar assim mesmo** na primeira vez. No macOS, tente abrir o app uma vez e depois libere em **Ajustes do Sistema → Privacidade e Segurança**.

## Seu primeiro mapa

1. Clique em **New map**, escolha o tamanho e o tipo de terreno e clique em **Generate map**. Você recebe terreno, bases, metal, gêiseres, árvores e grama, tudo equilibrado.
2. Mude o que quiser. O botão esquerdo usa a ferramenta, o direito gira a câmera e a roda aproxima.
3. Abra **Pathing** e confira se os veículos chegam a todas as bases.
4. Clique em **Export .sd7**. A lista mostra o que ainda falta. Se o BAR estiver instalado na pasta padrão, **Install in BAR** coloca o mapa direto no jogo.

## Jogue online

O Skirmish aceita qualquer mapa da sua pasta, mas as salas online só oferecem mapas que a equipe do BAR adicionou ao jogo. Para colocar o seu:

1. Jogue uma partida completa nele no Skirmish e passe pela [lista de verificação](https://www.beyondallreason.info/guide/map-checklist).
2. Entre no **[Discord do BAR](https://discord.gg/beyond-all-reason)**, abra o canal **#mapping**, crie um tópico para o seu mapa e anexe o `.sd7`.
3. Marque **@mapper** no tópico e melhore o mapa com as opiniões.
4. Quando estiver pronto, peça ali a revisão formal e anexe o `.sd7` final. Dois revisores precisam aprovar. Veja [como funciona a revisão](https://www.beyondallreason.info/guide/map-reviews-process).

O editor mostra esses passos depois de cada exportação e em **Help → Publish your map in BAR**.

## O que ele faz

| | |
|---|---|
| **Terreno** | Elevar, rebaixar, suavizar, nivelar, rampa, ruído, terraços, erosão e carimbos, inclusive com suas imagens em tons de cinza. Seis formas de pincel, duas delas redesenhadas a cada uso |
| **Gerar** | Vales, ilhas, cânions, platôs, crateras ou terreno plano, com erosão de chuva. O gerador abre passagens até ligar todas as bases |
| **Textura** | Quatro camadas que seguem a inclinação e a altura, mais pintura à mão. Use suas cores, imagens repetidas ou uma textura pronta. Pinte o quanto o chão brilha |
| **Metal** | Jazidas e gêiseres, com o rendimento de cada uma. O metal exposto é pintado sob cada jazida. Coloque à mão ou distribua por igual |
| **Objetos** | Árvores, rochas e cristais que já vêm no jogo, mais árvores folhosas, bétulas, palmeiras, samambaias, plantas alienígenas e pedregulhos feitos para o editor. Importe seus modelos `.glb`, `.gltf`, `.obj` ou `.s3o`, ou aproveite os de outro mapa. Veja quanto metal e energia cada grupo rende ao ser reciclado, nas mesmas áreas que o jogo desenha. Coloque unidades e construções para avaliar a escala do mapa |
| **Partida** | Posições e áreas iniciais para até 16 equipes. As áreas podem ser polígonos, e cada número de equipes pode ter as suas |
| **Tipos e grama** | Velocidade por tipo de terreno e densidade da grama |
| **Ambiente** | Sol, névoa, vento, maré, água, lava e céu, com seis predefinições |
| **Rotas** | Onde passam veículos, bots e unidades all-terrain, e o caminho mais curto entre dois pontos |

Espelho, rotação, quatro cantos e diagonal funcionam em todos os modos. Tudo pode ser desfeito, e uma cópia automática protege o que não foi salvo.

<table>
<tr>
<td width="50%"><img src="docs/features.png" alt="Objetos, com uma árvore importada"><br>Objetos, com uma árvore importada</td>
<td width="50%"><img src="docs/pathing.png" alt="Teste de rota para veículos"><br>Teste de rota para veículos</td>
</tr>
<tr>
<td><img src="docs/environment.png" alt="A predefinição de lava"><br>A predefinição de lava</td>
<td><img src="docs/about.png" alt="Versão e links"><br>Versão e links</td>
</tr>
</table>

## Arquivos

| | Abre | Salva |
|---|:-:|:-:|
| Projeto `.barmap` | ✓ | ✓ |
| Mapa `.sd7` | ✓ | ✓ |
| `.smf` com seu `.smt` | ✓ | |
| Imagens de altura, textura, metal, tipos e grama | ✓ | ✓ |
| Modelos `.glb` `.gltf` `.obj` `.s3o` | ✓ | |

Você também pode arrastar qualquer um deles para a janela. O mapa exportado contém `.smf` e `.smt`, mapas de normais, especular e splat, quatro texturas de detalhe, grama, áreas iniciais, configuração de lava e `mapinfo.lua`.

## Atalhos

| | |
|---|---|
| Arrastar com o direito / com o do meio / roda | Girar / mover / aproximar |
| `WASD` | Mover a câmera |
| `Ctrl` + roda, ou `[` `]` | Raio do pincel |
| `Shift` + roda | Força do pincel |
| `1` a `0` | Modos, de cima para baixo |
| `V` | 3D ou vista de cima |
| `Alt` + clique | Nivelar: pegar a altura sob o cursor |
| `F1` | A lista completa |

## Bom saber

- Os mapas exportados foram carregados no motor Spring 106, antecessor do Recoil que o BAR usa, e lidos pelo conversor de mapas do próprio BAR. Jogue o seu mapa no BAR antes de publicar.
- Abrir um `.sd7` preserva terreno, metal, objetos, modelos, posições iniciais e configurações. Uma cópia tem a mesma textura do chão e os mesmos mapas de relevo e de brilho do original onde você não pintou. Scripts, como efeitos de clima, não são mantidos.
- O lobby do BAR tira as áreas iniciais do próprio banco de mapas. As áreas que você desenha vão no mapa como referência para esse cadastro. Os mapas que estão no banco abrem com as áreas deles.
- A imagem de prévia, nas **configurações do mapa**, vira o minimapa. O lobby mostra a imagem enviada ao BAR junto com o mapa, então salve-a por ali.
- As árvores, rochas e cristais do jogo aparecem como formas simples no editor. Os modelos importados aparecem como são.
- Antes de enviar um mapa, leia a [lista de verificação do BAR](https://www.beyondallreason.info/guide/map-checklist).
- **Jogadores de IA:** a BARbarian não precisa de nada especial no mapa. Ela usa os pontos de metal que o jogo encontra, que são os que você coloca, e começa dentro da área de início do time dela. Nada no código dela evita lava, então ela pode entrar nela.

## Sem abrir a janela

```sh
bar-map-editor generate valley.sd7 --style valleys --size 12x12 --seed 7 --players 4 --name "Valley"
bar-map-editor check valley.sd7
bar-map-editor export valley.barmap valley.sd7
```

## Compilar o código

```sh
git clone https://github.com/jbrandelero/beyond-all-reason-map-editor
cd beyond-all-reason-map-editor
cargo run --release
```

Basta ter uma versão atual do [Rust](https://rustup.rs).

`cargo test` confere a ida e volta dos formatos, o equilíbrio dos mapas gerados e as traduções. O código fica em `src`: `doc.rs` é o mapa, `terrain.rs` os pincéis e o gerador, `bake.rs` a textura, `smf.rs` e `files.rs` os formatos, `render.rs` a vista 3D, e `app.rs`, `panels.rs` e `dialogs.rs` a interface.

### Adicionar um idioma

Copie [`lang/es.json`](lang/es.json), traduza o lado direito e salve, por exemplo, como `lang/pt.json` em uma pasta `lang` ao lado do programa. Ele aparece no menu de idiomas na próxima abertura. Pull requests com novos idiomas são bem-vindos.

### Versões

Todo push é testado e compilado para Windows, Linux e macOS. Para publicar uma versão, aumente `version` no `Cargo.toml` e faça push para a `main`. O GitHub Actions cuida do resto.

## Licença

[GPL v2](LICENSE) ou qualquer versão posterior. As fontes Barlow e B612 Mono usam a SIL Open Font License. As áreas iniciais dos mapas do BAR vêm do [maps-metadata](https://github.com/beyond-all-reason/maps-metadata), sob a Apache License 2.0.

Este é um projeto independente, sem vínculo com a equipe do Beyond All Reason. O formato dos mapas segue o código do [motor Recoil](https://github.com/beyond-all-reason/RecoilEngine), e o fluxo de trabalho segue o [guia de mapas do BAR](https://www.beyondallreason.info/guide/mapmaking-resources).

O irmão dele: [Rulesmith, o editor de modos de jogo](https://github.com/jbrandelero/beyond-all-reason-setting-editor).

## Patrocínio

<a href="https://brandelero.co"><img src="docs/sponsor.png" height="48" alt="Brandelero Consulting"></a>

Patrocinado pela [Brandelero](https://brandelero.co), desenvolvimento de software sob medida.
