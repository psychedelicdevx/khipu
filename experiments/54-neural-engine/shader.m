#import <Metal/Metal.h>

static NSString *source = @"kernel void crunch(device uint *totals [[buffer(0)]], uint task [[thread_position_in_grid]]) {\n"
    "    uint seed = task + 1, total = 0;\n"
    "    for (uint i = 0; i < 1000; i++) total = (total + i * seed) % 1000003;\n"
    "    totals[task] = total;\n}\n";

int main(int count, char **arguments) {
    @autoreleasepool {
        id<MTLDevice> device = MTLCreateSystemDefaultDevice();
        NSError *error;
        id<MTLLibrary> library = [device newLibraryWithSource:source options:nil error:&error];
        id<MTLComputePipelineState> pipeline = [device newComputePipelineStateWithFunction:[library newFunctionWithName:@"crunch"] error:&error];
        if (!pipeline) { fprintf(stderr, "%s\n", error.description.UTF8String); return 1; }
        id<MTLBuffer> totals = [device newBufferWithLength:400000 options:MTLResourceStorageModeShared];
        id<MTLCommandQueue> queue = [device newCommandQueue];
        long sum = 0;
        for (int run = 0; run < atoi(arguments[1]); run++) @autoreleasepool {
            id<MTLCommandBuffer> commands = [queue commandBuffer];
            id<MTLComputeCommandEncoder> encoder = [commands computeCommandEncoder];
            [encoder setComputePipelineState:pipeline];
            [encoder setBuffer:totals offset:0 atIndex:0];
            [encoder dispatchThreads:MTLSizeMake(100000, 1, 1) threadsPerThreadgroup:MTLSizeMake(pipeline.maxTotalThreadsPerThreadgroup, 1, 1)];
            [encoder endEncoding];
            [commands commit];
            [commands waitUntilCompleted];
            sum = 0;
            for (int task = 0; task < 100000; task++) sum += ((uint32_t *)totals.contents)[task];
        }
        printf("%ld\n", sum);
    }
}
