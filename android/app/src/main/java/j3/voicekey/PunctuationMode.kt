package j3.voicekey

enum class PunctuationMode(val id: String, val label: String, val desc: String) {
    Keep("keep", "保留全部", "模型给什么就上屏什么"),
    Trailing("trailing", "只去句尾标点", "保留句中的逗号、顿号、分号、冒号，只去掉结尾的句号、叹号、问号"),
    Strip("strip", "去掉全部标点", "上屏前删掉逗号、句号等全部标点；小数点、千分位、时间和网址中的符号保留");

    companion object {
        fun of(id: String?) = entries.firstOrNull { it.id == id }
    }
}
