package com.rex.android.core.model

import kotlinx.serialization.KSerializer
import kotlinx.serialization.Serializable
import kotlinx.serialization.SerializationException
import kotlinx.serialization.descriptors.PrimitiveKind
import kotlinx.serialization.descriptors.PrimitiveSerialDescriptor
import kotlinx.serialization.encoding.Decoder
import kotlinx.serialization.encoding.Encoder
import kotlinx.serialization.json.JsonDecoder
import kotlinx.serialization.json.JsonPrimitive

@Serializable(with = TicksSerializer::class)
@JvmInline
value class Ticks(val raw: Long)

@Serializable(with = BytesSerializer::class)
@JvmInline
value class Bytes(val raw: ULong)

object TicksSerializer : KSerializer<Ticks> {
    override val descriptor = PrimitiveSerialDescriptor("rex.Ticks", PrimitiveKind.STRING)
    override fun serialize(encoder: Encoder, value: Ticks) = encoder.encodeString(value.raw.toString())
    override fun deserialize(decoder: Decoder): Ticks {
        val raw = decoder.decimalString(SIGNED).toLongOrNull()
            ?: throw SerializationException("Ticks are outside the signed 64-bit range")
        return Ticks(raw)
    }
}

object BytesSerializer : KSerializer<Bytes> {
    override val descriptor = PrimitiveSerialDescriptor("rex.Bytes", PrimitiveKind.STRING)
    override fun serialize(encoder: Encoder, value: Bytes) = encoder.encodeString(value.raw.toString())
    override fun deserialize(decoder: Decoder): Bytes {
        val raw = decoder.decimalString(UNSIGNED).toULongOrNull()
            ?: throw SerializationException("Bytes are outside the unsigned 64-bit range")
        return Bytes(raw)
    }
}

private val SIGNED = Regex("-?[0-9]+")
private val UNSIGNED = Regex("[0-9]+")

private fun Decoder.decimalString(pattern: Regex): String {
    val value = if (this is JsonDecoder) {
        val item = decodeJsonElement() as? JsonPrimitive
        if (item == null || !item.isString) throw SerializationException("Expected a decimal string")
        item.content
    } else {
        decodeString()
    }
    if (!pattern.matches(value)) throw SerializationException("Expected a decimal string")
    return value
}

