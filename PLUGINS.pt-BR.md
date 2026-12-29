# Plugins

O Streamerz roda plugins WebAssembly da pasta `plugins` ao lado do `streamerz.json` (página Plugins,
Abrir pasta). Um plugin é um arquivo `.wasm`; o nome do arquivo é o ID dele. Os plugins ficam desligados até
serem ligados na página Plugins, e um desligado não é carregado. Eles rodam em um interpretador (wasmi) na
thread do motor do Streamerz, sem acesso a arquivos ou à rede além do que o Streamerz oferece abaixo, e cada
evento pode executar até 200 milhões de instruções antes de ser interrompido.

`plugins/dice` é um exemplo completo em Rust:

    cd plugins/dice
    cargo build --release --target wasm32-unknown-unknown
    cp target/wasm32-unknown-unknown/release/dice.wasm <streamerz folder>/plugins/

Qualquer linguagem que compile para WebAssembly serve; JSON é o único formato.

## O que um plugin exporta

- `memory`
- `alloc(len: i32) -> i32`: espaço para `len` bytes em que o Streamerz escreve JSON (o plugin passa a ser dono dele).
- `manifest() -> i64`: o manifesto dele, em JSON (veja abaixo).
- `on_event(ptr: i32, len: i32) -> i64`: um evento, em JSON; a resposta dele, ou 0.

Uma resposta `i64` é `ptr << 32 | len` de um JSON na memória do plugin, lido na hora.

## O que ele importa

`streamerz.call(ptr: i32, len: i32) -> i64`: um pedido, em JSON `{"op": ...}`. Estes respondem na hora:

| op | resposta |
|---|---|
| `settings` | os ajustes do plugin, `{key: value}` |
| `global_get` `{name, persisted?}` | o valor da global, ou null |
| `now` | `{"unix": seconds}` |

Estes respondem 0 e rodam logo depois que o evento retorna:

| op | o que faz |
|---|---|
| `log` `{text}` | uma linha no registro |
| `say` `{platform, text, bot?}` | envia para um chat (twitch, youtube, kick, tiktok) |
| `run_action` `{action, args?}` | executa uma ação, pelo nome ou ID |
| `global_set` `{name, value, persisted?}` | define uma global |
| `trigger` `{event, args?}` | dispara um dos gatilhos dele: as ações que o usam rodam |
| `http` `{id, method?, url, headers?, body?}` | um pedido na web; a resposta chega como um evento `http` |
| `timer` `{id, ms, repeat?}` | um evento `timer` depois de `ms` (várias vezes com `repeat`) |
| `timer_cancel` `{id}` | para esse temporizador |

## O manifesto

    {
      "name": "Dice", "version": "1.0.0", "about": "What it does.",
      "settings": [{"key": "sides", "label": "Sides", "kind": "number", "default": 6}],
      "subactions": [{"name": "Roll dice", "about": "...", "fields": [{"key": "count", "kind": "number"}]}],
      "triggers": [{"name": "Rolled a six", "about": "..."}],
      "events": ["TwitchChatMessage"]
    }

O `kind` de um campo é `text`, `lines`, `number`, `bool` ou `choice` (com `choices`; o valor é o
índice). `events` são os nomes de gatilho do Streamer.bot que ele ouve (`"*"` para todos).

## Eventos

| kind | com |
|---|---|
| `start` | `settings`: ele foi ligado (ou o Streamerz iniciou) |
| `settings` | `settings`: eles mudaram |
| `trigger` | `name`, `args`: um gatilho que ele escuta disparou |
| `subaction` | `name`, `fields`, `args`: uma das subações dele roda; responda `{"args": {...}}` para acrescentar variáveis, `{"stop": true}` para parar a ação |
| `http` | `id`, `status`, `body` (ou `error`) |
| `timer` | `id` |

Nas ações, as subações dele são guardadas como tipo 99800 (`plugin`, `name` e os campos) e os gatilhos como
tipo 99801 (`plugin`, `event`); o Streamer.bot ignora os dois ao importar.
