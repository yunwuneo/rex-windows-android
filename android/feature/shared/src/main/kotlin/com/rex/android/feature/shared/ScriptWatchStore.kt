package com.rex.android.feature.shared

import android.content.Context
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.*

data class ScriptWatchRecord(val installId: String, val item: JsonObject, val flags: Set<UserMediaFlag>) {
    val id get() = item.string("id").orEmpty()
    val card get() = ScriptMedia(installId, item).toCard()
}

class ScriptWatchStore(context: Context) {
    private val disk = context.applicationContext.getSharedPreferences("rex_script_watch", Context.MODE_PRIVATE)
    private val lock = Mutex()
    private val state = MutableStateFlow<Map<String, List<ScriptWatchRecord>>>(emptyMap())
    val records = state.asStateFlow()

    suspend fun load(environment: String) {
        lock.withLock {
            val entries = withContext(Dispatchers.IO) { read(environment) }
            state.value = state.value + (environment to entries)
        }
    }

    suspend fun toggle(environment: String, item: ScriptMedia, flag: UserMediaFlag, selected: Boolean) {
        lock.withLock {
            val entries = withContext(Dispatchers.IO) {
                val records = read(environment)
                val previous = records.firstOrNull { it.id == item.id && it.installId == item.installId }
                val flags = previous?.flags.orEmpty().let { if (selected) it + flag else it - flag }
                val entry = ScriptWatchRecord(item.installId, buildJsonObject {
                    put("id", item.id)
                    put("title", item.title)
                    put("type", item.type)
                    item.year?.let { put("releaseDate", it) }
                }, flags)
                val next = records.filterNot { it.id == item.id && it.installId == item.installId }.let {
                    if (flags.isEmpty()) it else listOf(entry) + it
                }
                val json = buildJsonArray {
                    next.forEach { record -> addJsonObject {
                        put("installId", record.installId)
                        put("item", record.item)
                        put("flags", buildJsonArray { record.flags.forEach { add(it.name) } })
                    } }
                }
                check(disk.edit().putString(environment, json.toString()).commit())
                next
            }
            state.value = state.value + (environment to entries)
        }
    }

    private fun read(environment: String): List<ScriptWatchRecord> {
        val value = disk.getString(environment, null) ?: return emptyList()
        val nodes = runCatching { rexUiJson.parseToJsonElement(value).objects() }.getOrDefault(emptyList())
        return nodes.mapNotNull { node ->
            val installId = node.string("installId") ?: return@mapNotNull null
            val item = node["item"].asObject()
            if (item.string("id").isNullOrBlank()) return@mapNotNull null
            val names = (node["flags"] as? JsonArray)?.mapNotNull { (it as? JsonPrimitive)?.contentOrNull }.orEmpty()
            ScriptWatchRecord(installId, item, UserMediaFlag.entries.filter { it.name in names }.toSet())
        }
    }
}
