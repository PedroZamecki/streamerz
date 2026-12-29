# Streamer.bot / Decks (subações)

Os Decks do Streamer.bot são um app web que funciona pela integração com o site do Streamer.bot (a nuvem dele),
que o Streamerz não usa (PLAN.md). Essas subações são mantidas quando importadas, então nada se perde, e
são puladas quando rodam, com uma linha no registro (uma vez por tipo).

## Item Set State

- Classe: subação
- Código: 21001
- Tipo: StreamerBotDeckItemSetState
- Categoria: Streamer.bot/Decks
- Requisitos: nada

Liga, desliga ou alterna um item de um deck.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID do deck | `deckId` | O ID do deck. |
| Nome do deck | `deckName` | O nome do deck, usado quando o ID do deck está vazio. |
| ID do item | `itemId` | O ID do item. |
| Nome do item | `itemName` | O nome do item. |
| Estado | `state` | 0 Ativar, 1 Desativar, 2 Alternar. Qualquer valor diferente de 0 ou 1 alterna. |

### Argumentos

Nenhum valor definido.

### Observações

- Não é executada pelo Streamerz (veja o topo desta página).

## Item Toggle State

- Classe: subação
- Código: 21002
- Tipo: StreamerBotDeckItemToggleState
- Categoria: Streamer.bot/Decks
- Requisitos: nada

Inverte o estado ligado ou desligado de um item de deck.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID do deck | `deckId` | O ID do deck. |
| Nome do deck | `deckName` | O nome do deck, usado quando o ID do deck está vazio. |
| ID do item | `itemId` | O ID do item. |
| Nome do item | `itemName` | O nome do item. |

### Argumentos

Nenhum valor definido.

### Observações

- Não é executada pelo Streamerz (veja o topo desta página).

## Item Set Title

- Classe: subação
- Código: 21003
- Tipo: StreamerBotDeckItemSetTitle
- Categoria: Streamer.bot/Decks
- Requisitos: nada

Define o título e a cor de um item de deck e se ele está ligado.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID do deck | `deckId` | O ID do deck. |
| Nome do deck | `deckName` | O nome do deck, usado quando o ID do deck está vazio. |
| ID do item | `itemId` | O ID do item. |
| Nome do item | `itemName` | O nome do item. |
| Cor | `color` | A cor do item. |
| Título | `title` | O título mostrado no item. |
| Estado | `state` | 0 Ativar, 1 Desativar, 2 Alternar. Qualquer valor diferente de 0 ou 1 alterna. |

### Argumentos

Nenhum valor definido.

### Observações

- Não é executada pelo Streamerz (veja o topo desta página).

## Item Set Background

- Classe: subação
- Código: 21004
- Tipo: StreamerBotDeckItemSetBackground
- Categoria: Streamer.bot/Decks
- Requisitos: nada

Define o fundo de um item de deck a partir de uma URL, além da cor e do estado.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID do deck | `deckId` | O ID do deck. |
| Nome do deck | `deckName` | O nome do deck, usado quando o ID do deck está vazio. |
| ID do item | `itemId` | O ID do item. |
| Nome do item | `itemName` | O nome do item. |
| Cor | `color` | A cor do item. |
| URL | `url` | O endereço da imagem de fundo. |
| ID do arquivo | `fileId` | O ID de um arquivo. |
| Estado | `state` | 0 Ativar, 1 Desativar, 2 Alternar. Qualquer valor diferente de 0 ou 1 alterna. |

### Argumentos

Nenhum valor definido.

### Observações

- Não é executada pelo Streamerz (veja o topo desta página).

## Item Set Icon

- Classe: subação
- Código: 21005
- Tipo: StreamerBotDeckItemSetIcon
- Categoria: Streamer.bot/Decks
- Requisitos: nada

Define o ícone de um item de deck, além da cor e do estado. A URL é usada quando definida, senão o nome.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID do deck | `deckId` | O ID do deck. |
| Nome do deck | `deckName` | O nome do deck, usado quando o ID do deck está vazio. |
| ID do item | `itemId` | O ID do item. |
| Nome do item | `itemName` | O nome do item. |
| Cor | `color` | A cor do item. |
| Nome | `name` | O nome do ícone. |
| URL | `url` | O endereço da imagem do ícone. |
| ID do arquivo | `fileId` | O ID de um arquivo. |
| Estado | `state` | 0 Ativar, 1 Desativar, 2 Alternar. Qualquer valor diferente de 0 ou 1 alterna. |

### Argumentos

Nenhum valor definido.

### Observações

- Não é executada pelo Streamerz (veja o topo desta página).

## Item Set Value

- Classe: subação
- Código: 21006
- Tipo: StreamerBotDeckItemSetValue
- Categoria: Streamer.bot/Decks
- Requisitos: nada

Define o valor de um item de deck e se ele está ligado.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID do deck | `deckId` | O ID do deck. |
| Nome do deck | `deckName` | O nome do deck, usado quando o ID do deck está vazio. |
| ID do item | `itemId` | O ID do item. |
| Nome do item | `itemName` | O nome do item. |
| Valor | `value` | O valor mostrado no item. |
| Estado | `state` | 0 Ativar, 1 Desativar, 2 Alternar. Qualquer valor diferente de 0 ou 1 alterna. |

### Argumentos

Nenhum valor definido.

### Observações

- Não é executada pelo Streamerz (veja o topo desta página).

## Deck Notify

- Classe: subação
- Código: 21007
- Tipo: StreamerBotDeckNotify
- Categoria: Streamer.bot/Decks
- Requisitos: nada

Escreve no registro de depuração uma notificação para um deck: título, descrição e cor.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID do deck | `deckId` | O ID do deck. |
| Nome do deck | `deckName` | O nome do deck, usado quando o ID do deck está vazio. |
| Título | `title` | O título da notificação. |
| Descrição | `description` | O texto da notificação. Pode ter várias linhas. |
| Cor | `color` | A cor da notificação. |
| ID do som | `soundId` | O ID de um som. |

### Argumentos

Nenhum valor definido.

### Observações

- Não é executada pelo Streamerz (veja o topo desta página).

## Page Set

- Classe: subação
- Código: 21008
- Tipo: StreamerBotDeckPageSet
- Categoria: Streamer.bot/Decks
- Requisitos: nada

Define a página de um deck com um número.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID do deck | `deckId` | O ID do deck. |
| Nome do deck | `deckName` | O nome do deck, usado quando o ID do deck está vazio. |
| Página | `page` | O número da página, um número inteiro. |

### Argumentos

Nenhum valor definido.

### Observações

- Não é executada pelo Streamerz (veja o topo desta página).

## Page Next

- Classe: subação
- Código: 21009
- Tipo: StreamerBotDeckPageNext
- Categoria: Streamer.bot/Decks
- Requisitos: nada

Leva um deck à próxima página, uma a mais que a atual.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID do deck | `deckId` | O ID do deck. |
| Nome do deck | `deckName` | O nome do deck, usado quando o ID do deck está vazio. |

### Argumentos

Nenhum valor definido.

### Observações

- Não é executada pelo Streamerz (veja o topo desta página).

## Page Previous

- Classe: subação
- Código: 21010
- Tipo: StreamerBotDeckPagePrev
- Categoria: Streamer.bot/Decks
- Requisitos: nada

Leva um deck à página anterior, uma a menos que a atual.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID do deck | `deckId` | O ID do deck. |
| Nome do deck | `deckName` | O nome do deck, usado quando o ID do deck está vazio. |

### Argumentos

Nenhum valor definido.

### Observações

- Não é executada pelo Streamerz (veja o topo desta página).
