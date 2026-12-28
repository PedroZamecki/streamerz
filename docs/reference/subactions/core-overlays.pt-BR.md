# Core / Overlays (subações)

Subações que enviam dados para páginas de overlay. Um overlay é um arquivo `.html` guardado em um grupo de ações e servido pelo Streamerz. Veja [Overlays](../../OVERLAYS.pt-BR.md).

## Overlay

- Classe: subação
- Código: 99880
- Tipo: StreamerzOverlayPublish
- Categoria: Core/Overlays
- Requisitos: o servidor HTTP ligado, para as páginas ouvirem (a subação em si sempre funciona)

Define um tópico de overlay. As páginas de overlay que ouvem esse tópico recebem o valor na hora, e uma página aberta depois começa com o último valor. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Tópico | `topic` | O nome que a página ouve, como `score`. Variáveis como `%user%` são preenchidas. Um tópico vazio não faz nada. |
| Valor | `value` | Texto, número ou JSON. As variáveis são preenchidas primeiro. Um texto que é JSON válido (`5`, `true`, `{"a": 1}`) chega como esse valor; o resto chega como texto. |

### Argumentos

Nenhum valor definido.

### Observações

- O Streamerz guarda o último valor de no máximo 64 tópicos.
- `viewers` e `ad` já existem; publique com outros nomes.

## Set Overlay Control

- Classe: subação
- Código: 99881
- Tipo: StreamerzSetOverlayControl
- Categoria: Core/Overlays
- Requisitos: um overlay com controles ao vivo (`meta.template.controls`)

Define um controle ao vivo de um overlay, como fazem a aba Ao vivo e o painel dele: as páginas do overlay recebem na hora (`streamerz.control`), o valor é mantido entre reinícios e Overlay Control Changed dispara com `from` igual a `action`. Um botão é pressionado. Esta subação é só do Streamerz: o Streamer.bot não a tem.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Overlay | `overlay` | O nome do overlay, escolhido entre os overlays ou digitado. As variáveis são preenchidas. |
| Controle | `control` | O nome do controle, como `show`. As variáveis são preenchidas. |
| Valor | `value` | O valor: `true` ou `false` para um liga/desliga, um número para um controle deslizante ou número, uma das opções para uma escolha, `#rrggbb` para uma cor, texto para texto. Um botão o ignora. As variáveis são preenchidas primeiro; um texto que é JSON válido chega como esse valor. |

### Argumentos

- `controlValue`: o valor definido, como o controle o guarda (o de um controle deslizante fica dentro dos limites).

### Observações

- Um valor que o controle não aceita (uma palavra em um controle deslizante, uma opção que a escolha não tem) é recusado e informado no registro; o controle mantém o valor dele.
- Uma ação executada por Overlay Control Changed que define um controle não dispara o gatilho de novo, então duas ações não ficam se definindo para sempre.

## Mostrar chat flutuante

- Classe: subação
- Código: 99882
- Tipo: StreamerzShowFloatingChat
- Categoria: Core/Overlays

Mostra a janela de chat salva. Ela usa as mensagens do Chat deste computador. Isso não dispara Floating Chat Changed.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

## Ocultar chat flutuante

- Classe: subação
- Código: 99883
- Tipo: StreamerzHideFloatingChat
- Categoria: Core/Overlays

Fecha a janela flutuante e mantém as configurações dela. Isso não dispara Floating Chat Changed.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

## Bloquear chat flutuante

- Classe: subação
- Código: 99884
- Tipo: StreamerzLockFloatingChat
- Categoria: Core/Overlays

Defina `operation` como `lock`, `unlock` ou `toggle`. Quando travada, os cliques chegam ao jogo. Isso não dispara Floating Chat Changed.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Operação | `operation` | `lock`, `unlock` ou `toggle`. |

### Argumentos

Nenhum valor definido.

## Estilo do chat flutuante

- Classe: subação
- Código: 99885
- Tipo: StreamerzFloatingChatLook
- Categoria: Core/Overlays

Defina `look` como `default`, `compact` ou `bubble`. Isso não dispara Floating Chat Changed.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Estilo | `look` | `default`, `compact` ou `bubble`. |

### Argumentos

Nenhum valor definido.

## Controlar janela flutuante

- Classe: subação
- Código: 99886
- Tipo: StreamerzFloatingWindow
- Categoria: Core/Overlays

Mostra, esconde, trava, move ou muda uma das suas janelas flutuantes (a página Flutuante). Isso não dispara Floating
Window Changed.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Nome | `window` | O nome ou o ID da janela. |
| Operação | `operation` | `show`, `hide`, `toggle`, `lock`, `unlock`, `toggleLock`, `center`, `set`, `load` ou `reload`. |
| Valor | `value` | Para `set`, as configurações a mudar, em JSON, como `{"width": 500}`. Para `load`, o endereço de uma página web. |

### Argumentos

Nenhum valor definido.
