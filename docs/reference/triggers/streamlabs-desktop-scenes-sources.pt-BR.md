# Streamlabs Desktop / Scenes & Sources (gatilhos)

Gatilhos para cenas no Streamlabs Desktop, como uma troca de cena.

## Scene Changed

- Classe: gatilho
- Código: 22003
- Tipo: StreamlabsDesktopSceneChanged
- Categoria: Streamlabs Desktop/Scenes & Sources
- Requisitos: uma conexão com o Streamlabs Desktop configurada no Streamerz (host, porta e token)

Dispara quando o Streamlabs Desktop troca para outra cena.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão (nenhuma: qualquer) | `sdId` | O ID da conexão a corresponder. Vazio (ou o ID só de zeros) corresponde a qualquer conexão. |
| Cena (vazio: qualquer) | `sceneName` | O nome da cena, exatamente como está no Streamlabs Desktop. Vazio corresponde a qualquer cena. |

### Argumentos

- `sd.id`: o ID da conexão.
- `sd.name`: o nome da conexão.
- `sd.host`: o host que a conexão usa.
- `sd.sceneName`: a cena para a qual o Streamlabs Desktop trocou.

### Quando

Quando o Streamlabs Desktop informa uma troca de cena em uma conexão que está de pé.

### Observações

- O nome da cena no filtro precisa coincidir exatamente com o nome da cena.
