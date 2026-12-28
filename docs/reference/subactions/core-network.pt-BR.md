# Core / Network (subações)

Subações que falam com a rede: transmissões UDP e requisições HTTP.

## UDP Broadcast

- Classe: subação
- Código: 2
- Tipo: UdpBroadcast
- Categoria: Core/Network
- Requisitos: nada

Envia o conteúdo como uma transmissão UDP (broadcast) para `255.255.255.255` na porta.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Porta | `port` | A porta de destino, como número inteiro. |
| Conteúdo | `payload` | O texto a enviar. Pode ter várias linhas. |

### Argumentos

Nenhum valor definido.

### Observações

- As variáveis do conteúdo são preenchidas primeiro.
- Um envio que falha é registrado como erro.

## Fetch URL

- Classe: subação
- Código: 1007
- Tipo: FetchUrl
- Categoria: Core/Network
- Requisitos: nada

Chama uma URL (um GET por padrão) e coloca a resposta em uma variável.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| URL | `url` | O endereço a acessar. As variáveis são preenchidas primeiro. |
| Nome da variável | `variableName` | A variável que recebe o corpo ou os valores do JSON. |
| Cabeçalhos (Nome=valor) | `headers` | Cabeçalhos extras da requisição. As variáveis dos valores são preenchidas. |
| Ler como JSON | `parseAsJson` | Ligado: lê o corpo como JSON e o divide em valores. |
| Tipo automático | `autoType` | Ligado: um valor que parece um número ou um booleano recebe esse tipo. |
| Método | `method` | GET, POST, PUT, PATCH ou DELETE. Só no Streamerz: o Streamer.bot sempre faz um GET. |
| Corpo | `body` | O que um POST, PUT ou PATCH envia. As variáveis são preenchidas primeiro. Só no Streamerz. |
| Tipo de conteúdo | `contentType` | O tipo do corpo. Vazio: `application/json` quando o corpo é JSON, senão `text/plain`. Um cabeçalho `Content-Type` tem prioridade. Só no Streamerz. |

### Argumentos

- Sem Ler como JSON, a variável indicada por `variableName` guarda o corpo como texto.
- `httpStatus` (o número da resposta, 0 quando não houve) e `httpOk` (verdadeiro para 2xx) são sempre definidos.
- Com Ler como JSON, cada valor vai para a variável como `variable.key`. Valores aninhados vão para `variable.key.inner`, e itens de lista para `variable.list[0]`. Um nulo vira um texto vazio.

### Observações

- Só uma resposta 2xx conta. Qualquer outro status é registrado como erro. Nesse caso, um GET define apenas `httpStatus` e `httpOk`; com outro método, o corpo da resposta ainda é definido, para você ler a mensagem de erro de uma API.
- Com Ler como JSON ligado, um corpo que não é JSON é registrado como erro e nada é definido.
