package com.rex.android.feature.shared

import com.rex.android.core.model.BoardSection
import com.rex.android.core.model.BoardWidgetStyle
import com.rex.android.core.model.HomeBoard
import com.rex.android.core.model.ServiceConfig
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import org.junit.Assert.*
import org.junit.Test
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.delay
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import kotlinx.coroutines.withContext

class SharedStateTest {
    private fun section(id: String) = BoardSection(id, id, style = BoardWidgetStyle.BANNER, source = JsonObject(emptyMap()))
    private val original = HomeBoard("board", "environment", "Home", "local", locked = false, schemaVersion = 1,
        sections = listOf(section("a"), section("b")), sortOrder = 0, rev = 9, createdAt = 0, modifiedAt = 0)

    @Test fun editsAreIsolatedAndReversible() {
        val draft = BoardDraft(original).move("b", -1).duplicate("b", "copy").remove("a").add(section("c"))
            .change("c") { it.copy(style = BoardWidgetStyle.PERSON_RAIL, visible = false) }
        assertTrue(draft.changed)
        assertEquals(listOf("b", "copy", "c"), draft.sections.map { it.sectionId })
        assertEquals(BoardWidgetStyle.PERSON_RAIL, draft.sections.last().style)
        assertFalse(draft.sections.last().visible)
        assertEquals(listOf("a", "b"), original.sections.map { it.sectionId })
        assertFalse(BoardDraft(original).changed)
        assertEquals(9L, draft.board.rev)
    }

    @Test fun invalidMoveAndDuplicateLeaveDraftIntact() {
        val draft = BoardDraft(original)
        assertSame(draft, draft.move("a", -1))
        assertSame(draft, draft.move("missing", 1))
        assertSame(draft, draft.duplicate("b", "a"))
    }

    @Test fun searchDraftCancelRestoresCommittedSelection() {
        val original = SearchSelection(setOf("local"), JsonObject(mapOf("mediaType" to JsonPrimitive("Movie"))))
        val draft = SearchDraft(original).copy(value = SearchSelection(emptySet()))
        assertEquals(emptySet<String>(), draft.apply().sources)
        assertEquals(original, draft.cancel())
        assertNull(draft.reset().apply().sources)
        assertEquals("Movie", draft.cancel().filters.string("mediaType"))
    }

    @Test fun catalogQueryUsesServerParameterShapes() {
        val filters = JsonObject(mapOf("mediaType" to JsonPrimitive("Series"), "yearFrom" to JsonPrimitive(2020),
            "sortBy" to JsonPrimitive("SortName")))
        val query = catalogQuery("film", filters, 12)
        assertEquals("film", query.string("searchTerm"))
        assertEquals("[2020]", query["years"].toString())
        assertEquals("[\"Series\"]", query["includeItemTypes"].toString())
        assertEquals("[\"SortName\"]", query["sortBy"].toString())
    }

    @OptIn(ExperimentalCoroutinesApi::class)
    @Test fun canceledRequestCannotReplaceTheLatestResult() = runTest {
        Dispatchers.setMain(StandardTestDispatcher(testScheduler))
        try {
            val model = object : RexLoadViewModel<String>() {
                fun first() = load { withContext(NonCancellable) { delay(100); "stale" } }
                fun second() = load { "latest" }
            }
            model.first()
            runCurrent()
            model.second()
            runCurrent()
            assertEquals("latest", model.state.value.data)
            advanceTimeBy(120)
            runCurrent()
            assertEquals("latest", model.state.value.data)
            assertFalse(model.state.value.loading)
            model.first()
            runCurrent()
            model.cancel()
            assertFalse(model.state.value.loading)
            advanceTimeBy(120)
            runCurrent()
        } finally {
            Dispatchers.resetMain()
        }
    }

    @Test fun reverseProxySaveRequestPreservesBindingsOmitsBlanksAndPrefersExternal() {
        val existing = ServiceConfig(
            serviceId = "proxy:tv",
            serviceKind = "reverse_proxy",
            config = buildJsonObject {
                put("name", "TV Proxy")
                put("proxyUrl", "http://192.168.1.2:7890")
                put("username", "old-user")
                put("boundCatalogIds", JsonArray(listOf(JsonPrimitive("cat-1"))))
                put("enabled", true)
                put("applyToExternal", true)
            },
            hasSecret = true,
            hasSecondarySecret = false,
            rev = 5,
            createdAt = 1,
            modifiedAt = 2,
        )
        val request = buildServiceSaveRequest(
            serviceId = "proxy:tv",
            serviceKind = "reverse_proxy",
            existing = existing,
            addressKey = "proxyUrl",
            address = "   ",
            userKey = "username",
            username = "",
            secret = "",
            enabled = false,
            applyToExternal = true,
        )
        val cfg = request["config"].asObject()
        assertFalse(cfg.containsKey("proxyUrl"))
        assertFalse(cfg.containsKey("username"))
        assertEquals("TV Proxy", cfg.string("name"))
        assertEquals(listOf("cat-1"), (cfg["boundCatalogIds"] as JsonArray).map { (it as JsonPrimitive).content })
        assertTrue(cfg.flag("applyToExternal"))
        assertFalse(cfg.flag("enabled"))
        assertEquals("keep", request.string("secretAction"))
        assertEquals(5L, (request["expectedRev"] as JsonPrimitive).content.toLong())

        val secondary = existing.copy(
            serviceId = "proxy:other",
            config = buildJsonObject { put("applyToExternal", false) },
        )
        assertEquals("proxy:tv", selectReverseProxyConfig(listOf(secondary, existing), "proxy:mobile")?.serviceId)
    }
}
