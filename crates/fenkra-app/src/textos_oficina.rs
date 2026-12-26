// SPDX-License-Identifier: LGPL-2.1-or-later
//! Traduções do plano de corte das barras e do resumo de solda.

pub static TEXTOS: &[(&str, &str)] = &[
    ("Plano de corte das barras", "Bar cutting plan"),
    ("Comprimento da barra comercial, por exemplo 6000 ou 12000.", "Stock bar length, for example 6000 or 12000."),
    ("Serra", "Saw"),
    ("Largura do corte, perdida entre uma peça e a seguinte.", "Cut width, lost between one part and the next."),
    ("Sobra mínima", "Minimum offcut"),
    ("Retalho deste tamanho para cima volta ao estoque e não conta como perda.", "An offcut this long or longer goes back to stock and is not counted as waste."),
    ("Exportar plano em CSV…", "Export plan as CSV…"),
    ("Uma linha por peça, na ordem de corte de cada barra.", "One row per part, in the cutting order of each bar."),
    ("Plano de corte exportado", "Cutting plan exported"),
    ("barra(s)", "bar(s)"),
    ("Muitas peças: o plano é bom, mas não há garantia de que use o mínimo de barras.", "Many parts: the plan is good, but it is not guaranteed to use the fewest bars."),
    ("é maior que a barra e precisa de emenda", "is longer than the bar and needs a splice"),
    ("informe o comprimento da barra comercial, maior que 0", "enter the stock bar length, greater than 0"),
    ("a largura da serra e a sobra mínima não podem ser negativas", "saw width and minimum offcut cannot be negative"),
    ("Em todo o contorno", "All around"),
    ("Basta uma face de cada peça: o cordão dá a volta na peça do conjunto 1, sobre a face do conjunto 2. O símbolo leva o círculo de contorno.", "One face of each part is enough: the bead goes around the set 1 part, on the set 2 face. The symbol gets the all-around circle."),
    ("Outro lado também", "Other side too"),
    ("Solda também a face de trás da peça do conjunto 1. O símbolo sai dos dois lados.", "Also welds the back face of the set 1 part. The symbol shows both sides."),
    ("Perna do outro lado", "Other side leg"),
];
