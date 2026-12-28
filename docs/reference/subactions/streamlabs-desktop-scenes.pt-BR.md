# Streamlabs Desktop / Scenes (subações)

Cenas no Streamlabs Desktop: trocar para uma, ler a ativa e os filtros de uma cena. Rodam em uma conexão com o Streamlabs Desktop.

## Set Active Scene

- Classe: subação
- Código: 405
- Tipo: Set Active Scene
- Categoria: Streamlabs Desktop/Scenes
- Requisitos: uma conexão com o Streamlabs Desktop

Troca o Streamlabs Desktop para uma cena.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | O ID da conexão com o Streamlabs Desktop. Vazio: a conexão padrão. |
| Cena | `sceneName` | A cena para a qual trocar. As variáveis são preenchidas primeiro. |

### Argumentos

Nenhum valor definido.

## Get Current Scene

- Classe: subação
- Código: 414
- Tipo: Get Current Scene
- Categoria: Streamlabs Desktop/Scenes
- Requisitos: uma conexão com o Streamlabs Desktop

Lê o nome da cena ativa.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | O ID da conexão com o Streamlabs Desktop. Vazio: a conexão padrão. |

### Argumentos

Acrescenta `currentScene`, o nome da cena ativa.

## Set Scene Filter State

- Classe: subação
- Código: 417
- Tipo: Set Scene Filter State
- Categoria: Streamlabs Desktop/Scenes
- Requisitos: uma conexão com o Streamlabs Desktop

Mostra, esconde ou alterna um filtro da própria cena, não de uma fonte.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | O ID da conexão com o Streamlabs Desktop. Vazio: a conexão padrão. |
| Cena (vazio: a atual) | `sceneName` | O nome da cena. Vazio: a cena ativa. |
| Filtro | `filterName` | O nome do filtro. As variáveis são preenchidas primeiro. |
| Estado | `state` | 0 Visível, 1 Oculto, 2 Alternar. |

### Argumentos

Nenhum valor definido.

### Observações

- Funciona como Set Source Filter State, com a cena no lugar da fonte.
