package com.rex.android.core.model

import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json
import org.junit.Assert.*
import org.junit.Test

class RexNumbersTest {
    @Test fun keepsSignedAndUnsignedPrecision() {
        assertEquals(Ticks(Long.MIN_VALUE), Json.decodeFromString<Ticks>("\"-9223372036854775808\""))
        assertEquals("\"9007199254740993\"", Json.encodeToString(Ticks(9_007_199_254_740_993)))
        assertEquals(Bytes(ULong.MAX_VALUE), Json.decodeFromString<Bytes>("\"18446744073709551615\""))
        assertEquals("\"18446744073709551615\"", Json.encodeToString(Bytes(ULong.MAX_VALUE)))
    }

    @Test fun rejectsNumericTokensAndInvalidDecimalStrings() {
        listOf("9007199254740993", "\"1e16\"", "\"1.0\"", "\"+1\"", "\" 1\"", "\"9223372036854775808\"").forEach {
            assertThrows(SerializationException::class.java) { Json.decodeFromString<Ticks>(it) }
        }
        listOf("2", "\"-1\"", "\"18446744073709551616\"", "\"０\"").forEach {
            assertThrows(SerializationException::class.java) { Json.decodeFromString<Bytes>(it) }
        }
    }
}
