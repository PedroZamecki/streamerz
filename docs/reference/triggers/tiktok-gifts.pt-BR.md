# TikTok / Gifts & Coins (gatilhos)

Presentes enviados a uma live do TikTok. Precisam de um canal do TikTok definido: o Streamerz conecta à live dele sozinho.

## Gift

- Classe: gatilho
- Código: 41002
- Tipo: TikTokGift
- Categoria: TikTok/Gifts & Coins
- Requisitos: um canal do TikTok definido (sem nenhum, nada é aberto)

Dispara quando um presente chega em uma live do TikTok, opcionalmente para um presente escolhido e uma faixa de total de moedas.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Presente | `giftId` | Escolha um presente pela imagem, nome e preço. O Streamerz salva o ID exato dele (e o nome como `giftName`). Qualquer presente corresponde a todos. Um ID ainda pode ser definido em Editar JSON. |
| Executar quando | `giftDelivery` | 1: o presente ou combo se completa. 0: cada atualização do presente. Gatilhos novos usam 1. Gatilhos antigos sem esta configuração mantêm 0. Presentes comuns correspondem às duas opções. |
| Mínimo de moedas no total | `minCoins` | O valor unitário do presente vezes a quantidade acumulada precisa ser pelo menos este número. Zero não define mínimo. |
| Máximo de moedas no total | `maxCoins` | O mesmo total precisa ser no máximo este número. Zero não define máximo. Os limites são inclusivos. |

### Argumentos

- `user`: o apelido do espectador, ou o ID único quando não há apelido.
- `channel`: o canal como foi definido.
- `coins`: o valor desta mensagem de presente: os diamantes do presente vezes a contagem de repetições.
- `userTotalCoins`: as moedas que este espectador enviou nesta live.
- `giftId`, `giftName`, `giftType`, `diamondCount`, `repeatCount`, `repeatEnd` e `giftPictureUrl`: o presente como o TikTok enviou.
- Os demais campos de usuário do evento, como `userId` e `uniqueId`.

### Quando

Com Presente ou combo completo, um combo só corresponde na mensagem final (`repeatEnd`); um presente comum
corresponde assim que chega. Cada atualização do presente também corresponde às mensagens intermediárias do combo. O ID
do presente escolhido e todos os limites de moedas precisam coincidir antes de a ação entrar na fila.

### Exemplo

Escolha Rose em Presente e Presente ou combo completo em Rodar quando. Acrescente Send Message to Live Chat com
`Thanks, %user%, for %repeatCount% %giftName%!`. Um combo completo de três Roses roda uma vez com
`repeatCount` 3. Um presente diferente não corresponde. Testar correspondência do presente mostra o resultado destas regras sem
rodar uma ação nem enviar uma mensagem.

### Observações

- Um presente de combo (`giftType` 1) soma em `userTotalCoins` só quando a sequência termina (`repeatEnd`). O total não cresce a cada repetição.
- Os totais recomeçam a cada nova live.
- A lista de presentes carrega quando o formulário de presente abre sem uma: a lista pública do TikTok (sem precisar de login nem de live,
  no idioma do app) ou, ao vivo com a conta de navegador do TikTok pareada, a lista
  da própria live. O ícone de atualizar ao lado da busca de presentes a carrega de novo. Presentes novos não exigem uma
  atualização do app. A recepção pública funciona sem conta e sem catálogo.
- O gatilho salva o nome do presente (`giftName`) ao lado do ID, para se ler bem antes de uma lista carregar.
- Uma atualização que falha mantém utilizáveis as seleções conhecidas. Uma troca de sala ou de conta do navegador limpa a lista;
  respostas atrasadas do contexto antigo são descartadas. Presentes recebidos podem acrescentar entradas que faltam.
- Se uma mensagem de presente omite o nome, a imagem, o valor unitário ou o tipo de combo, o Streamerz preenche os
  detalhes que faltam com o catálogo da sala atual. Valores explícitos da mensagem têm prioridade.
- Cada atualização do presente traz a contagem acumulada do combo. Somar `coins` a cada atualização pode contar a mais.
  Use Presente ou combo completo para totais no estilo de doações.
- A eliminação de duplicados não é garantida se o TikTok repetir um evento. Mudanças de protocolo ou de assinatura
  ainda podem exigir uma atualização do conector.
