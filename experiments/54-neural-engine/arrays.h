#import <CoreML/CoreML.h>
#import <CoreVideo/CoreVideo.h>

static MLMultiArray *array(NSArray<NSNumber *> *shape) {
    size_t width = shape[3].intValue, height = shape[1].intValue * shape[2].intValue;
    CVPixelBufferRef buffer;
    NSDictionary *options = @{(id)kCVPixelBufferIOSurfacePropertiesKey: @{}};
    CVPixelBufferCreate(NULL, width, height, kCVPixelFormatType_OneComponent16Half, (__bridge CFDictionaryRef)options, &buffer);
    return [[MLMultiArray alloc] initWithPixelBuffer:buffer shape:shape];
}

static id<MLFeatureProvider> wrap(NSString *name, MLMultiArray *data) {
    return [[MLDictionaryFeatureProvider alloc] initWithDictionary:@{name: data} error:nil];
}
