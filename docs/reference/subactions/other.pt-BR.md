# Other (subações)

Subações que não são de uma categoria: marcadores de lugar, tipos que o Streamerz ainda não executa e os grupos que o If/Else e o Switch usam nos ramos.

## Nothing

- Classe: subação
- Código: 0
- Tipo: Nothing
- Categoria: Other
- Requisitos: nada

Não faz nada. O Streamerz ainda não a executa.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Observações

- Ainda não feito no Streamerz: o tipo é conhecido e mantido, mas nada o executa.

## SlobsRaw

- Classe: subação
- Código: 416
- Tipo: SlobsRaw
- Categoria: Other
- Requisitos: nada

Requisição crua do Streamlabs Desktop. O Streamerz ainda não a executa.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Observações

- Ainda não feito no Streamerz: o tipo é conhecido e mantido, mas nada o executa.

## Get Sub-Action State

- Classe: subação
- Código: 1029
- Tipo: GetSubActionState
- Categoria: Other
- Requisitos: nada

Lê o estado de uma subação. O Streamerz ainda não a executa.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Observações

- Ainda não feito no Streamerz: o tipo é conhecido e mantido, mas nada o executa.

## Lumia Stream Set Brightness

- Classe: subação
- Código: 6003
- Tipo: LumiaStreamSetBrightness
- Categoria: Other
- Requisitos: nada

Brilho do Lumia Stream. O Streamerz ainda não a executa.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Observações

- Ainda não feito no Streamerz: o tipo é conhecido e mantido, mas nada o executa.

## Switch Profile

- Classe: subação
- Código: 11003
- Tipo: StreamDeckSwitchProfile
- Categoria: Other
- Requisitos: nada

Troca de perfil do Stream Deck. O Streamerz ainda não a executa.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Observações

- Ainda não feito no Streamerz: o tipo é conhecido e mantido, mas nada o executa.

## Elgato Camera Hub Prompter Set Contrast

- Classe: subação
- Código: 14613
- Tipo: ElgatoCameraHubPrompterSetContrast
- Categoria: Other
- Requisitos: nada

Contraste do teleprompter do Elgato Camera Hub. O Streamerz ainda não a executa.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Observações

- Ainda não feito no Streamerz: o tipo é conhecido e mantido, mas nada o executa.

## Meld Studio Set Layer Rotation

- Classe: subação
- Código: 41015
- Tipo: MeldStudioSetLayerRotation
- Categoria: Other
- Requisitos: nada

Rotação de camada do Meld Studio. O Streamerz ainda não a executa.

### Campos

Nenhum.

### Argumentos

Nenhum valor definido.

### Observações

- Ainda não feito no Streamerz: o tipo é conhecido e mantido, mas nada o executa.

## Group

- Classe: subação
- Código: 99900
- Tipo: Group
- Categoria: Other
- Requisitos: nada

Um grupo de subações. Ele executa as subações em ordem, ou uma delas sorteada pelo peso quando Aleatório está ligado.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Nome | `name` | Um nome para o grupo. |
| Aleatório | `random` | Ligado: executa uma das subações de dentro, sorteada pelo peso. |
| Cor (#RRGGBB) | `color` | Uma cor para o grupo. |

### Argumentos

Nenhum valor definido.

### Observações

- As subações desativadas dentro do grupo são puladas.
- Com Aleatório ligado, a chance de cada subação segue o peso dela (veja Set Sub-Action Weight). Quando todos os pesos são 0, todas têm a mesma chance.
- Se uma subação de dentro encerra a execução antes da hora, o resto do grupo também é pulado.
- O motor não lê `name` nem `color` ao rodar o grupo.

## If True Group

- Classe: subação
- Código: 99901
- Tipo: IfTrueGroup
- Categoria: Other
- Requisitos: nada

O ramo de um If/Else que roda quando a condição é verdadeira.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Aleatório | `random` | Ligado: executa uma das subações de dentro, sorteada pelo peso. |

### Argumentos

Nenhum valor definido.

### Observações

- O Streamerz só o executa como o ramo verdadeiro de uma subação If/Else.
- As subações desativadas de dentro são puladas.

## If False Group

- Classe: subação
- Código: 99902
- Tipo: IfFalseGroup
- Categoria: Other
- Requisitos: nada

O ramo de um If/Else que roda quando a condição é falsa.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Aleatório | `random` | Ligado: executa uma das subações de dentro, sorteada pelo peso. |

### Argumentos

Nenhum valor definido.

### Observações

- O Streamerz só o executa como o ramo falso de uma subação If/Else.
- As subações desativadas de dentro são puladas.

## Switch Case

- Classe: subação
- Código: 99903
- Tipo: SwitchCaseGroup
- Categoria: Other
- Requisitos: nada

Um caso de um Switch. O primeiro caso cujos valores correspondem à entrada do Switch roda, e os outros são pulados.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Valores (um por linha) | `values` | Os valores a comparar, um por linha. |
| Diferenciar maiúsculas | `caseSensitive` | Ligado: maiúsculas e minúsculas precisam coincidir. Desligado por padrão. |
| Aleatório | `random` | Ligado: executa uma das subações de dentro, sorteada pelo peso. |

### Argumentos

Nenhum valor definido.

### Observações

- Sem diferenciar maiúsculas, a correspondência ignora maiúsculas e minúsculas.
- Quando o Switch tem Tipo automático ligado, números são comparados como números, então o mesmo valor escrito de dois jeitos pode corresponder.
- Um Switch Case só roda dentro de uma subação Switch.

## Switch Default

- Classe: subação
- Código: 99904
- Tipo: SwitchDefaultGroup
- Categoria: Other
- Requisitos: nada

O ramo padrão de um Switch. Ele roda quando nenhum Switch Case correspondeu.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Aleatório | `random` | Ligado: executa uma das subações de dentro, sorteada pelo peso. |

### Argumentos

Nenhum valor definido.

### Observações

- O Streamerz só o executa dentro de uma subação Switch, e só quando nenhum caso correspondeu.
- As subações desativadas de dentro são puladas.
