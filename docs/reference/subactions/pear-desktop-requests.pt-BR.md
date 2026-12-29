# Integrations / Pear Desktop / Song Requests (subações)

Estas mudam o grupo dos pedidos de música do Pear Desktop: aquele em que a ação está, senão o do modelo instalado.

## Abrir ou fechar pedidos

- Classe: subação
- Código: 99930
- Tipo: PearOpenorCloseSongRequests
- Categoria: Integrations/Pear Desktop/Song Requests
- Requisitos: o modelo de pedidos de música do Pear Desktop

Abre ou fecha os pedidos de música. Esta é uma extensão do Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Estado | `state` | Abrir, Fechar ou Alternar. |

### Argumentos

- `pearRequestsOpen`: `true` ou `false`, como texto.

## Limpar pedidos

- Classe: subação
- Código: 99931
- Tipo: PearClearSongRequests
- Categoria: Integrations/Pear Desktop/Song Requests
- Requisitos: nada

Esquece os pedidos de música em espera. As músicas continuam na fila do Pear Desktop. Esta é uma extensão do Streamerz.

### Campos

Sem configurações. Usa o Pear Desktop conectado.

### Argumentos

- `pearOk`: `true`.

## Alterar regra de pedidos

- Classe: subação
- Código: 99932
- Tipo: PearChangeRequestRule
- Categoria: Integrations/Pear Desktop/Song Requests
- Requisitos: o modelo de pedidos de música do Pear Desktop

Muda uma regra dos pedidos de música. Esta é uma extensão do Streamerz.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Regra | `rule` | Quem pode pedir, músicas por espectador, por inscrito, cargos sem limite, música mais longa, bloquear explícitas, quem pode pedir explícitas, quem pode pular, pular a própria, votos para pular, recarga para pular, quem controla o player ou onde os pedidos entram. |
| Valor | `value` | O novo valor. As variáveis são expandidas. |

### Argumentos

- `pearRule`: a chave da regra.
- `pearRuleValue`: o valor que ela tem agora.
