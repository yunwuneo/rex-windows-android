//!HOOK MAIN
//!BIND HOOKED
//!DESC Rex contrast-adaptive sharpening

vec4 hook() {
    vec4 center = HOOKED_tex(HOOKED_pos);
    vec3 top = HOOKED_texOff(vec2(0, -1)).rgb;
    vec3 bottom = HOOKED_texOff(vec2(0, 1)).rgb;
    vec3 left = HOOKED_texOff(vec2(-1, 0)).rgb;
    vec3 right = HOOKED_texOff(vec2(1, 0)).rgb;
    vec3 low = min(center.rgb, min(min(top, bottom), min(left, right)));
    vec3 high = max(center.rgb, max(max(top, bottom), max(left, right)));
    vec3 contrast = sqrt(clamp((high - low) / max(abs(high), vec3(0.001)), 0.0, 1.0));
    vec3 detail = center.rgb - (top + bottom + left + right) * 0.25;
    vec3 range = high - low;
    vec3 sharp = clamp(center.rgb + 0.35 * detail * (1.0 - contrast * 0.5), low - range * 0.1, high + range * 0.1);
    return vec4(sharp, center.a);
}
