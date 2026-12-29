# Integrations / IFTTT (subações)

Envia eventos ao IFTTT pelo serviço Maker Webhooks.

## IFTTT Notification (Basic)

- Classe: subação
- Código: 8001
- Tipo: IFTTTNotificationBasic
- Categoria: Integrations/IFTTT
- Requisitos: uma chave Maker do IFTTT, no argumento `iftttKey` ou `key`

Envia um evento ao IFTTT com o texto como `value1`. O nome do evento e o texto são preenchidos com variáveis primeiro.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Nome do evento | `eventName` | Texto. O evento do IFTTT a acionar. |
| Texto | `text` | Texto, com várias linhas. Enviado como `value1`. |

### Argumentos

Nenhum valor definido.

### Observações

- A chave não é uma configuração. O Streamerz a lê do argumento `iftttKey`, senão do argumento `key`.
- Sem chave, nada é enviado. O Streamerz registra um erro e para ali.
- Um nome de evento vazio é um erro, e nada é enviado.

## IFTTT Notification (Advanced)

- Classe: subação
- Código: 8002
- Tipo: IFTTTNotificationAdvanced
- Categoria: Integrations/IFTTT
- Requisitos: uma chave Maker do IFTTT, no argumento `iftttKey` ou `key`

Envia um evento ao IFTTT com argumentos nomeados. O nome do evento e o valor de cada argumento são preenchidos com variáveis primeiro.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Nome do evento | `eventName` | Texto. O evento do IFTTT a acionar. |
| Argumentos | `args` | Textos nomeados. |

### Argumentos

Nenhum valor definido.

### Observações

- Os cinco primeiros argumentos são enviados como `Argument1Name` e `Argument1Value` até `Argument5Name` e `Argument5Value`.
- Todos os argumentos também vão juntos como `ArgumentsJson`.
- `value1`, `value2` e `value3` são enviados como estão, quando estão nos argumentos.
- A chave funciona como na notificação Basic.
