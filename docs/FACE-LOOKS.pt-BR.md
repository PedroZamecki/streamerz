# Visuais próprios

Um visual é um pequeno texto JSON: o que um rosto usa. São só números e nomes: ele não executa nada e
abre apenas as imagens e modelos que estão ao lado. Um que não está certo é recusado com o
motivo, e o que estava em uso continua.

Há três jeitos de criar um:

- **Na página.** Abra **Filtros de rosto** e clique em **Criar o seu**. Abra um modelo 3D ou uma imagem, comece com uma forma ou
  a partir de qualquer visual. Tudo o que está abaixo tem um controle ali, e **Editar JSON** mostra o texto em si.
- **Com um assistente.** **Pedir a um assistente**, no mesmo lugar, abre o chat com a tarefa pronta. Ele escreve o visual,
  olha num manequim, e ele aparece na galeria.
- **À mão ou com qualquer cliente MCP.** O `obs_face` tem tudo: `guide` (esta página e o esquema), `read`, `write`, `check`,
  `render` e `use`. Veja [MCP](MCP.pt-BR.md).

## Onde fica guardado

Um visual é uma pasta dentro de `faces`, ao lado do `streamerz.json`, com o nome do visual:

| arquivo | |
| --- | --- |
| `look.json` | o visual, como descrito aqui |
| `shades.glb`, `ears.png` | o modelo ou a imagem que ele cita, se houver |
| `preview.png` | a imagem dele na galeria, desenhada quando é salvo |

**Abrir pasta**, no menu do botão direito do visual, vai até lá. Um visual salvo só é substituído depois que o OBS desenhou o novo, então um
erro nunca custa o que funcionava. Uma pasta que começa com `.draft-` é um visual que alguém está criando agora.

O `save_look` guarda só o texto, como `faces/NAME.json`. Os de antes continuam funcionando e viram uma pasta quando são
alterados na página.

## Compartilhar um

**Compartilhar como arquivo** grava um arquivo `.streamerz`: um zip com `about.json` (`{"format": 1, "kind": "look", "name": ...}`),
`look.json` e o modelo ou a imagem. Quem recebe abre com **Criar o seu**, ou solta na página. Ele diz
o que contém, mostra o visual num manequim e só o guarda quando a pessoa clica em Salvar.

## O formato

```json
{
  "id": "nose", "group": "animals", "on": "nose",
  "parts": [{"shape": "ball", "size": [1.2, 1.2, 1.2], "at": [0, -0.8, 7.6], "color": "#d8121f", "shine": 1}],
  "paint": [{"on": "lips", "color": "#c4203f", "strength": 0.8}],
  "magic": [{"what": "heart", "from": "cheek", "mirror": true, "when": "smile"}]
}
```

## Onde as coisas ficam

Tudo é medido em centímetros numa cabeça que olha para você: para a direita, para cima e na sua direção. Alguns lugares nela:

| | direita | cima | para a frente |
| --- | --- | --- | --- |
| meio de um olho | 3.2 | 2.6 | 4 |
| ponta do nariz | 0 | -1.1 | 7.5 |
| boca | 0 | -4.4 | 5.9 |
| queixo | 0 | -9.4 | 4.3 |
| topo da testa | 0 | 8.3 | 4.5 |
| orelha | 7.7 | 1 | -2.4 |

A cabeça na tela é medida para combinar, então um visual serve em qualquer rosto. `mirror` acrescenta o mesmo do outro lado.

Um lugar também pode ter nome: `forehead`, `brows`, `brow`, `eyes` (entre eles), `eye`, `nose`, `lip` (acima da boca),
`mouth`, `corner`, `chin`, `jaw`, `cheek`, `temple`, `ear`, ou um ponto da malha de rosto do MediaPipe, de 0 a 467.

`when` espera uma expressão: `mouth` (aberta), `brows` (levantadas), `smile`, `blink`, `wink_left`, `wink_right` (da
pessoa), `kiss`. Cores são `#rrggbb`. `dye: true` marca o que recebe a cor que a pessoa escolhe.

## O visual inteiro

| | |
| --- | --- |
| id, group | o nome dele, e um de animals, glasses, hats, makeup, paint, shape, magic, season, colour, room |
| when | o visual inteiro só durante uma expressão |
| on | o lugar em que as partes se penduram (`eyes`) |
| fit | true: cresce com a largura da cabeça |

## parts: formas sólidas

A cabeça esconde o que passa para trás dela, e luz, sombra e reflexos vêm sozinhos.

| shape | a partir de |
| --- | --- |
| ball | `size`: o raio em cada direção |
| lathe | `line`: pontos (distância do meio, altura), girados como num torno de oleiro |
| tube | `line` no espaço, `radius` (um, ou alguns ao longo da linha), `closed`, `flat` (achatado na profundidade) |
| plate | `line`: um contorno, `thick`, `puff` (estufa no meio), `centre` |

`round` é o quanto a linha é suave entre os pontos (6; 1 mantém os cantos). `size`, `turn` (graus em torno de direita, cima e
para a frente) e `at` o posicionam. `around` o repete em círculo, `out` afastado do meio. `curve` o dobra para trás nas
laterais e `lift` para cima, por um raio.

`color`, e `to` no topo. De 0 a 1: `shine`, `metal`, `glow`, `fuzz` (pelo, feltro), `clear` (1 é opaco, menos é
vidro). `sway`: centímetros que o topo fica para trás quando a cabeça se move; negativo para o que pende para baixo.

## paint: na pele

`on` indica um lugar (`lips`, `brow`, `eye`, `lid`, `upper lash`, `lower lash`, `face`), ou `line` tem pontos (direita, cima)
de um contorno. `closed: false` com `width` faz uma linha, e `taper` afina as pontas. `soft` é a largura da borda,
`strength` vai de 0 a 1. A pintura nunca cobre os olhos em si nem o interior da boca.

`mode`: `tint` (como maquiagem, a pele aparece por baixo), `cover` (como pintura de rosto), `soften` (suaviza a pele, sem cor).

## bends: outra forma

`at` um lugar, `reach` [direita, cima] em centímetros, `size` (0.45 a 3: 1.5 é uma vez e meia maior), `move` [direita, cima],
`mirror`, `when`. Nada fora do alcance se move. Um `move` de mais de 0.6 do alcance dobraria a imagem e é recusado.

## magic: efeitos

`what`: `heart`, `star`, `sparkle`, `bubble`, `snow`, `tear`, `confetti`, `note`, `flower`, `kiss`, além de `rainbow` e
`fire`, que saem da boca. `from` um lugar, `area` em volta dele, `when`, `mirror`. `rate` por segundo, `size`,
`speed`, `fall` (negativo sobe), `life` em segundos, `spread` e `angle` em graus, `color` ou `colors`.

## tone: a imagem inteira

`gray` e `edge` (cantos mais escuros) de 0 a 1. `warm`, `contrast` e `bright` de -1 a 1. Um visual só com tone
nem procura um rosto.

## behind: o quarto

O que acontece com tudo o que não é uma pessoa, cada um de 0 a 1: `clear` (1 remove, e aparece o que estiver embaixo da câmera na
cena), `blur`, `dim` e `gray`. Um visual só com isso não procura um rosto. Junto com parts ou paint,
eles são desenhados por cima, então um chapéu nunca é cortado.

```json
{"id": "stage", "group": "room", "behind": {"dim": 0.8, "blur": 0.4}}
```

Enquanto o modelo não está pronto, ou depois que a placa de vídeo falhou, tudo conta como quarto: ele nunca aparece por acidente.
Precisa de uma placa com OpenGL 4.3 ou Direct3D 11. Em outra, é recusado com o motivo.

## Limites

64 KiB de texto, 96 peças, 60.000 vértices, 16 bends e 8 efeitos num visual, 12 visuais ao mesmo tempo.

## Trazer um modelo

Na página, qualquer `.glb` serve, seja qual for o tamanho, a posição ou o programa: o Streamerz mantém os triângulos e as cores que o complemento
desenha, põe o meio do modelo no zero, deixa o maior lado com 10 cm e o assenta no lugar com `keys`. Ossos
e o movimento próprio do modelo são ignorados. `write` com `fit: true` faz o mesmo para um assistente.

À mão, exporte um objeto rígido como um arquivo glTF 2 binário. Ponha a origem onde a ponte dos óculos
toca o nariz. As posições são em metros, então um par de óculos tem cerca de 0.14 de largura. O visual fica
`{"id": "mine", "group": "glasses", "model": "shades.glb", "on": "eyes"}`, com o arquivo ao lado. Posição, ângulo,
opacidade e tamanho funcionam nele como em qualquer outro.

Use um único buffer embutido, malhas de triângulos, posições e normais em float, índices sem sinal e o primeiro conjunto UV
(pares de float). As normais são calculadas se faltarem. Cor do material, mapas de metálico, rugosidade, oclusão, emissão, alfa
e normal em espaço tangente são amostrados nos **vértices** ao carregar. Isso troca o detalhe fino de textura em superfícies
esparsas por nenhuma leitura extra de textura no desenho. Exporte tangentes para mapas de normais. O shader usa o nível de
luz do rosto, o reflexo do ambiente dele e a profundidade da cabeça. Um modelo estático ganha uma sombra de contato suave
estimada pelos vértices. Ele não enxerga fios de cabelo um a um.

A primeira animação se repete. Anime translação, rotação ou escala uniforme positiva de uma única raiz sem
transformação inicial. Use STEP ou LINEAR e até 1024 quadros-chave por canal. Ponha as partes estáticas sob essa raiz.
Skins, morph targets, arquivos separados, compressão e extensões obrigatórias não são aceitos.

Mantenha a animação inteira a até 60 cm da âncora, o GLB abaixo de 8 MiB, o JSON abaixo de 512 KiB, 256 nós,
24 níveis, 60000 vértices e 100000 triângulos. Embuta no máximo oito imagens PNG ou JPEG de até 2048 por 2048
e 32 MiB decodificados no total. Um modelo recusado deixa o visual anterior em uso.

## Arquivos, variáveis e movimento

Um visual é o `look.json` numa pasta própria, com as imagens e modelos que ele usa ao lado.

```json
{
  "id": "orbit", "group": "hats", "on": "forehead",
  "variables": {
    "size": {"min": 0.2, "max": 1.5, "default": 0.65},
    "ink": {"default": "#e9af51"}
  },
  "parts": [
    {"shape": "ball", "size": "$size", "at": [0, 11, 3], "metal": 0.8, "color": "$ink", "sway": 0.4}
  ],
  "keys": [
    {"seconds": 0, "move": [0, 0, 0], "scale": 1},
    {"seconds": 1, "move": [0, 0.5, 0], "scale": 1.1},
    {"seconds": 2, "move": [0, 0, 0], "scale": 1}
  ]
}
```

Uma referência substitui um valor. Números têm um mínimo e um máximo. Cores usam seis dígitos hexadecimais.
Envie `values` junto com a camada para trocar os padrões. Um presente pode mudar o tamanho substituindo uma camada com a mesma chave.
Os keys se repetem, com interpolação linear em segundos. Dois keys iguais, em 0 e 1, põem algo num lugar sem movê-lo:
é o que os controles deslizantes e o arraste da página escrevem. Um visual que se move sozinho é movido por inteiro. Move é em centímetros, scale é uniforme e turn é em graus
em torno dos três eixos. Use `when` para gatilhos de expressão e `sway` para molas nas partes.

Para um modelo, use `"model":"shades.glb"`. Para uma imagem, use `"image":"ears.png"`. Ponha os arquivos ao lado do JSON,
sem caminho nem URL. Uma folha de sprites dispõe os quadros numa única linha horizontal. Defina `frames` e `fps`.

## Um shader para a imagem inteira

O último `shader` ativo roda depois do tone. Este exemplo desloca a cor e passa uma faixa fraca pela imagem.

```json
{"shader":{"red":[1.04,0,0,0.02],"blue":[0.05,0,0.95,0],"wave":[6,3,-2,0],"gain":[0.05,0.01,-0.02,-0.12]}}
```

Cada um de `red`, `green` e `blue` é uma linha que multiplica [red, green, blue, 1]. Linhas ausentes deixam o canal como está.
A onda é o seno do produto escalar de `wave` e [u, v, segundos, 1], com UVs de 0 a 1. A amplitude são
os três primeiros valores de `gain`. O último soma um múltiplo do quadrado da distância até o centro. Os resultados ficam entre
0 e 1 e mantêm o alfa original. Cada linha tem quatro números de -4 a 4, ou de -100 a 100 para wave.
O programa tem um orçamento fixo de instruções. Ele não pode fazer loops, abrir outras texturas nem compilar código no driver.

## Criar um efeito de uma vez

Use `obs_face` com `op: effects` para conferir o módulo carregado. `op: effect` com `effect: bonk`
devolve um desenho que você pode editar. Para criar um do zero, comece com este pedido.

```json
{
  "op":"preview_effect",
  "frameMs":460,
  "art":{
    "id":"pop",
    "effect":{"duration":1.5,"impact":0.4,"stars":true},
    "parts":[{"shape":"ball","at":[0,-1,8],"size":2,"color":"#ef235a","shine":1}],
    "keys":[
      {"seconds":0,"move":[-12,6,0],"scale":0.1},
      {"seconds":0.4,"scale":1.3},
      {"seconds":0.6,"scale":1},
      {"seconds":1.5,"move":[13,-5,0],"scale":0.01}
    ],
    "magic":[{"what":"confetti","from":"nose","rate":30,"spread":120}]
  }
}
```

Use `check_effect` com a mesma arte para conferir sem imagem. A prévia usa o manequim.
Duration vai de 0.25 a 30 segundos e cobre todos os keys. Impact inicia a deformação, a explosão de partículas e as estrelas
em órbita opcionais. Para usar um GLB, troque parts por `"model":"toy.glb"` e inclua `files` como num visual.
Use `save_effect` com a arte e o nome Pop. O módulo desenha o rascunho antes de o Streamerz salvar.
O mesmo arquivo JSON pode ser adicionado com **Importar** na Galeria do Streamerz, no OBS.

```json
{"op":"play","camera":"Camera","effect":"own:Pop","size":100,"speed":125}
```

Uma reprodução dura uma vez. Uma nova substitui a anterior. `stop` a encerra antes e deixa os visuais que ficam em uso.
