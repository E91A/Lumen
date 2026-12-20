ENCODING = r"""
const exerciseEncoding=()=>{
    const input=('\uFEFFa\u0000c\uD800\uDC00\uDFFFb').repeat(75);
    const expected=input.replace(/\uDFFF/g,'\uFFFD');
    const encoder=new TextEncoder();
    const actual=encoder.encode(input);
    const packed=new Uint8Array(actual.length+12);
    packed.fill(255);
    const dest=packed.subarray(5,5+actual.length);
    const {read,written}=encoder.encodeInto(input,dest);
    if(read!==input.length || written!==actual.length || !actual.every((v,i)=>v===dest[i]))return false;
    const decoder=new TextDecoder('utf-8',{fatal:true});
    if(decoder.decode(dest,{stream:true})!==expected.slice(1)||decoder.decode(dest)!==expected)return false;
    const view=new DataView(packed.buffer,5,actual.length);
    if(decoder.decode(view)!==expected.slice(1))return false;
    if(new TextDecoder('utf-8',{ignoreBOM:true}).decode(view)!==expected)return false;
    const head=decoder.decode(actual.subarray(0,7),{stream:true});
    if(head+decoder.decode(actual.subarray(7))!==expected.slice(1))return false;
    const invalid=actual.slice();
    invalid[3]=0xFF;
    try{decoder.decode(invalid);return false;}catch(error){if(!(error instanceof TypeError))return false;}
    if(new TextDecoder().decode(invalid)!=='\uFFFD'+expected.slice(2))return false;
    return decoder.decode(actual)===expected.slice(1);
};
"""
