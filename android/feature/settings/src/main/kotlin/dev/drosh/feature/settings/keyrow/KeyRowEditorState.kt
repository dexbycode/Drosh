package dev.drosh.feature.settings.keyrow

/**
 * The key row editor's list rules, as pure transformations.
 *
 * Every function takes the arrangement as slugs and returns a new one. Nothing
 * here validates: a layout is accepted only after Rust's `applyLayout` says so,
 * and this reducer never decides that a slug exists or that a group may be
 * empty. That keeps one authority for "is this layout real".
 */
object KeyRowEditorState {

    /** Move a key within its own group. Out-of-range moves are a no-op. */
    fun moveWithin(groups: List<List<String>>, groupIndex: Int, from: Int, to: Int): List<List<String>> {
        val group = groups.getOrNull(groupIndex) ?: return groups
        if (from == to || from !in group.indices || to !in group.indices) return groups
        val moved = group.toMutableList()
        moved.add(to, moved.removeAt(from))
        return groups.toMutableList().also { it[groupIndex] = moved }
    }

    /** Move a key to another group. Empty source groups are dropped. */
    fun moveToGroup(
        groups: List<List<String>>,
        fromGroup: Int,
        keyIndex: Int,
        toGroup: Int,
    ): List<List<String>> {
        val source = groups.getOrNull(fromGroup) ?: return groups
        val slug = source.getOrNull(keyIndex) ?: return groups
        if (toGroup !in groups.indices || toGroup == fromGroup) return groups
        val next = groups.map { it.toMutableList() }.toMutableList()
        next[fromGroup].removeAt(keyIndex)
        next[toGroup].add(slug)
        // Dropping the now-empty source group cannot move the target: the move
        // is already done, and only the result is compacted.
        return next.filter { it.isNotEmpty() }
    }

    /** Add a slug to a group, refusing one already placed. */
    fun add(groups: List<List<String>>, slug: String, groupIndex: Int): List<List<String>> {
        if (groups.any { it.contains(slug) }) return groups
        val next = groups.map { it.toMutableList() }.toMutableList()
        if (groupIndex !in next.indices) {
            next += mutableListOf(slug)
        } else {
            next[groupIndex].add(slug)
        }
        return next
    }

    /**
     * Remove a key. Removing a group's last key drops the group; removing the
     * row's last group is refused, because an empty row is not a layout.
     */
    fun remove(groups: List<List<String>>, groupIndex: Int, keyIndex: Int): List<List<String>> {
        val group = groups.getOrNull(groupIndex) ?: return groups
        if (keyIndex !in group.indices) return groups
        val next = groups.map { it.toMutableList() }.toMutableList()
        next[groupIndex].removeAt(keyIndex)
        val nonEmpty = next.filter { it.isNotEmpty() }
        return if (nonEmpty.isEmpty()) groups else nonEmpty
    }

    /** The default arrangement, as a reducer step for "reset". */
    fun reset(default: List<List<String>>): List<List<String>> = default
}